<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR names: evaluation of a ledger for names

Research date: **23 December 2026**. The design it led to is in
[tur-names.md](../architecture/tur-names.md), the decision in
[ADR-0031](../adr/0031-tur-names.md) (proposed), the threats in the
[threat model](../architecture/tur-network-threat-model.md), section 4.2.

This is desk research. Nothing here was built or run. **It is not legal advice.**
It was written about the *first* version of the design, before any code was read, and
it changed that design. Sections 0 to 11 and the appendix are the evaluation as it
was made; where it says "the design", it means that first version. What the design
did about each finding is in the table below. Notes added later begin with
**Project note**.

## Summary

- **The core of the first design held up.** A small ledger without a token, which
  every node verifies for itself, with ownership epochs and transfers in two steps,
  does what the owner's brief asks at its centre. Its consensus rules are a faithful
  reading of a published protocol, Streamlet.
- **What surrounds the core did not.** Names could be taken by any witness that saw a
  registration early. They cost nothing and never expire. A stolen owner key took a
  name at once and for good. Two statements about trust were too generous.
- **A ledger is needed for two things only**: strangers who want the same name, and an
  acceptance that races a cancellation or a deadline. Everything else about names works
  without agreement on order.
- **Nobody runs Streamlet in production**, and no maintained Rust implementation of it was
  found. For a prototype it is a reasonable choice. It should stay replaceable.
- **The witnesses are chosen by somebody.** With four of them, two can stop the ledger or
  refuse one person's operations, and leave no evidence. How to open the set to
  everybody without a token is unsolved everywhere.
- **`mycompany.ai` is the largest problem outside the technology.** `.ai` belongs to the
  internet and to a government. No rule of a ledger repairs a collision; only another
  suffix does. A suffix under `.alt` cannot collide.
- **Free names are taken by scripts.** No counter-example was found. The closest
  precedent ended with 28 real sites among 196,023 names. No mechanism is free, open
  to everybody and proof against squatting.
- **"Atomic" sale of a name for money is not possible** without a payment asset on the same
  ledger, which the brief does not require and this project does not want.
- **Alternative name systems are in retreat.** In 2026 one large seller of such names left
  the business, another called them a craze, and a third is reported to have applied for its suffix with
  ICANN.
- **Eighteen questions for a lawyer** are in section 5.9. None is answered.

## What the design did about each finding

"Built" means in code, and tested with simulated witnesses only: `services/tur-names/`,
run 51267422379, commit `545dcf1`. "Built, daemons" means that a test with whole daemons on
loopback, in one process on one CI machine, exercises it as well: run 51255306781, commit
`05d20af`. "Built, routers": also between separate processes behind simulated routers, run
51265837835, commit `07674d5`. Sections 0 to 11 are older than the code's first run and were left as they were.
The letters are the amendments of the design
([tur-names.md](../architecture/tur-names.md), section 1), which also names the tests.

| Finding | What it says | What the design did about it | State |
|---|---|---|---|
| D1 | A witness can take a name it sees being registered | **H**: a hash is announced first; the name is revealed later and counts only if the hash is old enough. A follower keeps the registration to itself until then | Built, routers. The attack itself: simulated |
| D2 | `ai` is a real domain, `tur` a country's code | A suffix can have several labels, so `tur.alt` is possible. The command line warns about every suffix that does not end in `.alt`. The simulated demonstration runs with both names | Built. **The choice is the owner's** (question 1) |
| D3 | A thief removes the recovery keys at once and cancels a recovery alone | **P**: a guard that delays a transfer, other keys and other recovery keys, with a veto by the recovery keys; and a recovery that the owner alone cannot cancel. The owner chooses both | Built. **Off by default, and then the finding stands.** It also needs somebody who watches, and no program does |
| D4 | No cost, no expiry: squatting and growth without end | **K**: names expire, with free renewal and a period of grace. The daily limit counts announcements for each key and still does not bind | Expiry built. **Squatting is open:** the policy is the owner's (questions 2 and 3). The history still grows without end |
| D5 | The ledger never goes quiet | **A**: a leader proposes only if an operation waits, or if an operation in the chain is not final yet | Built |
| D6 | A follower that is cut off reports an old owner without a warning | **O**: witnesses sign how far they are; every answer says whether two thirds confirmed it lately, and as of when. The gateway shows nothing if that is too long ago | Built, routers |
| D7 | More than one third can censor; the design said two thirds | **J**: the statements about trust were corrected. Nothing in the rules can change the fact | A fact, stated. With two of four witnesses away the ledger of the daemons stops, as it should, also behind routers |
| D8 | The freeze during a transfer had gaps; acceptance was not bound to what was inspected | **E**: administrators, managers and delegated sub-names are frozen as well. Since nothing can change while the name is offered, what a recipient inspects *after* the offer is on the ledger is what they get. The names below, of both kinds, are listed for the recipient | Built. No test with daemons has a sub-name |
| D9 | An administrator could create sub-names that can never be taken back | **E**: administrators create delegated sub-names only | Built |
| D10 | One counter let anybody void the signed operation of another | **D**: answers to an offer, a recovery or a guarded change, and the dismissal of an administrator, are bound to what they answer and to the epoch, not to the version. For other operations the version still counts | Built |
| D11 | Identifiers covered signatures; no fixed rule for checking one | **C**: identifiers cover what is signed only; one rule, that of `ring`, one signature at a time | Built |
| D12 | "Ledger time" was ambiguous | **G**: an operation is judged at the time of its own block; a follower does not use blocks ahead of its clock. That witnesses need authenticated time is a duty of their operators | Built; the duty is stated only. All clocks in the tests agree |
| D13 | No way to change keys but a transfer | **L**: `rotate-owner`. The new keys have to sign too | Built |
| D14 | Counters of a removed sub-name could restart | **E**: they go on, and so does the history | Built |
| D15 | `xn--` labels and look-alikes | **F**: labels with `--` at the third and fourth character are refused. A warning about names that look like others does not exist | Built, **the warning is open** |
| D16 | The seller still controls the content after the sale | **M**: a target can be pinned to one version, also in the moment of accepting. Not pinned is still the default, with a warning. The daemon prints what a pin needs and keeps the version, within limits | Built, daemons |
| D17 | Four fixed witnesses, no way to replace one, no plan to distribute the genesis document | Stated as a limit. A person can compare the ledger's identifier. Since a witness that lost its disk waits for the others, one more that is gone for good stops a ledger of four | **Open, and more pressing** (questions 4, 5 and 10) |
| D18 | A swap with a payment elsewhere would depend on this ledger never stalling | The marketplace stays a design; the word "atomic" is not used for it | Designed only |
| D19 | The whole history in each record; a permanent public record of people's keys | **N**: the state is bound to a running hash of the history. The blocks keep everything, so the question of erasure stays | Built; **the legal question is open** (question 8) |
| D20 | No tag for the signature scheme, no way to keys that resist quantum computers | An owner key begins with a byte for its scheme, and only Ed25519 is defined. There is no plan for a second one | Built in part, **open** |
| D21 | Passing on operations, when they stop waiting, and what a proposer stores were not stated | **B**: operations are passed on, and wait until they are in a final block or can never be valid. The proposal is stored like a vote. The daemon writes both before it sends. A witness without that record is silent first | Built, routers; the lost record: daemons |

Recommended by the evaluation and **still not there**: a receive request that the
recipient signs and the owner answers; a line "you know this key" or "you do not"; a
program that watches a person's names and tells them (the library can answer the question,
no program asks it); at least seven witnesses before anybody relies on a ledger, which is
the owner's question 4.

---

## 0. Verdict in brief and how to read this

Reviewed: the owner's third brief ("TUR domains") and the first version of the design, both of 23 December 2026. Only the design was read, not the implementation.

**The core is sound.** A small, tokenless ledger that every node verifies, with per-name records, ownership epochs and two-phase transfers, does what the brief asks at its centre: a transfer that needs both parties, cannot be ambiguous, kills old credentials, and can be checked by anyone. The consensus rules are a faithful reading of the published protocol. The design's own list of limits is more honest than most projects manage.

**What surrounds the core is where it will go wrong.** The serious problems are not in consensus. They are in the namespace (a look-alike of a real DNS suffix; free, perpetual, first-come names registered in clear text), in key theft (instant, final, and not helped by the recovery design), and in two statements about the trust model that are too generous (who can censor; whether a lookup is current).

| Question | Short answer |
|---|---|
| Is the design sound? | The ledger and the transfer state machine: yes, with repairs. The namespace policy: no |
| Does a name registry need consensus? | For open first-come registration and cancellable transfers: yes. For everything else: no. A total order is more than the minimum and is the simplest correct choice |
| Is Streamlet a reasonable choice? | For a prototype, yes. Nobody runs it in production and no maintained Rust implementation exists; keep it replaceable |
| Is the "propose only when needed" rule safe? | Safe. As written it never goes quiet (a bug in the rule, not in safety) |
| Is ledger time sound? | Yes against a minority, with three conditions (section 3.5 b) |
| Who are the witnesses, honestly? | A consortium chosen by whoever writes the genesis document. More than a third of them can censor |
| Should commit–reveal be in the prototype? | **Yes** |
| Can the marketplace be "atomic"? | Not without a payment asset on the ledger |
| Does the recovery design protect against theft? | No, as it says itself; and it can be made much better (section 8.4) |
| What is the biggest non-technical risk? | `mycompany.ai` |

**Findings register.** The numbers are used throughout.

| # | Finding | Where |
|---|---|---|
| D1 | First registrations can be front-run by any witness; no commit–reveal | 9.3 |
| D2 | An open suffix that is a real DNS domain (`ai`); `tur` is a country's ISO code | 5 |
| D3 | Recovery: the owner key can remove recovery at once and cancel alone; recovery keys are a second way to take a name | 8 |
| D4 | No cost and no expiry: squatting and unbounded state; the per-key limit does not bind | 6 |
| D5 | The silence rule never goes quiet as written | 3.5 a |
| D6 | A quiet chain gives followers no freshness signal; a cut-off follower reports a stale owner | 3.6 |
| D7 | More than one third of witnesses (2 of 4) can censor or halt, without evidence; the documents say two thirds | 3.6 |
| D8 | The pending-transfer freeze does not cover administrators, managers or the sub-tree; acceptance is not bound to what was inspected | 9.1 |
| D9 | An administrator with `subnames` can create independent, irrevocable sub-names | 9.1 |
| D10 | One shared version counter lets any party invalidate the others' signed operations | 9.1 |
| D11 | Ids are computed over signature bytes; no fixed Ed25519 verification rule | 3.5 c |
| D12 | "Ledger time" must mean the containing block's epoch; followers should bound it; witnesses need authenticated time | 3.5 b |
| D13 | No operation to rotate owner keys other than a transfer | 9.1 |
| D14 | Counters of a removed and re-created sub-name may restart, reopening replay | 9.1 |
| D15 | `xn--` labels and ASCII confusables | 9.2 |
| D16 | After a transfer the old owner still controls the content the name points at | 9.2 |
| D17 | Four fixed witnesses: no replacement path; old-key attacks once the set can change; genesis distribution unspecified | 4.4, 4.5 |
| D18 | A hash-locked swap's safety would depend on this ledger's liveness | 7.4 |
| D19 | Full history inside each record; permanent public history of keys | 9.2, 5.8 |
| D20 | No signature-scheme tag; no path to post-quantum keys | 9.2 |
| D21 | Operation gossip, pending-set rule and proposer persistence unstated | 3.5 a, 9.2 |

**How to read the evidence.**

- A URL follows each sourced claim. Quotation marks mean the words are the source's.
- **"Not verified"** means I could not confirm it from a primary source. **"(S)"** means taken from a search summary without opening the page. **"From memory"** means not re-fetched in this session.
- Pages were read through a fetching tool that summarises. Before quoting any passage in a published document, open the page and check the wording.
- Sections 2.3, 3.5, 3.6, 8.4 and 9 are my own analysis of the design. They are reasoning, not citations, and should be checked against the tests.
- Research was done by five parallel sub-searches and assembled by me. I re-opened a sample of the most surprising claims (the Handshake transfer rules, the ENS commit–reveal rule, the 2026 ICANN round, the ISO code) and they held. I did not re-open everything.

---
## 1. Prior systems for decentralized names, and what happened to them

### 1.0 What changed in 2026 (read this first)

| System | 2026 event | Source |
|---|---|---|
| ENS | "Namechain", its planned own layer-2 chain, was cancelled on 6 Feb 2026: "deploy ENSv2 exclusively on Ethereum L1, and cease development of Namechain". ENSv2 went live on Ethereum on 27 Oct 2026; upgrading is optional | https://ens.domains/blog/post/ens-staying-on-ethereum ; https://ens.domains/blog/post/ensv2-live-on-mainnet |
| Handshake | Namecheap sold the Namebase marketplace in January 2026 and ended all Handshake registrations, renewals and management on 10 Jun 2026 | https://domainnamewire.com/2026/01/28/namecheap-sells-handshake-marketplace-namebase/ ; https://www.namecheap.com/status-updates/namecheap-handshake-tlds-update/ |
| Unstoppable Domains | On 16 Mar 2026 its chief executive said blockchain names were "part of the crypto craze in 2021" and "did not cross the chasm". Ordinary DNS is over 90% of the business | https://domainincite.com/31583-unstoppable-focuses-on-proper-domains-admits-crypto-was-craze |
| Solana Name Service | `.sol` registrations paused on 17 Aug 2026; existing names re-labelled `.sns`; the Solana Foundation applied to ICANN for `.sol` (secondary source only) | https://solanacompass.com/projects/Solana_Name_Service |
| Namecoin | Still maintained (commits on 21 Dec 2026). `.bit` drew 11 applicants in ICANN's 2026 round (who they are: not verified) | https://www.namecoin.org/news/ ; https://www.networkworld.com/article/4233275/icann-set-to-expand-gtld-brands-ai-and-crypto-all-get-new-domains.html |
| Sovrin (identity ledger with foundation-approved validators) | Foundation dissolved 21 May 2025; the ledger survives as a read-only archive on one server | https://sovrin.org/the-sovrin-foundation-has-been-dissolved-but-sovrin-mainnet-remains/ |
| did:plc (Bluesky's identity directory) | Moved toward an independent Swiss association (announced 19 Sep 2025) | https://atproto.com/blog/plc-directory-org |

The pattern: the alternative-suffix systems are in retreat toward the ICANN root, or dead commercially. The systems that are growing (Bluesky handles, key transparency) anchor human-readable names in the DNS and use their own machinery only for keys.

### 1.1 Comparison

| System | Ownership record | Transfer | Sub-names | Recovery | Cost | Who can censor or seize | Scale (date) | State, late 2026 |
|---|---|---|---|---|---|---|---|---|
| **Namecoin** (2011) | A name held by an address on its own proof-of-work chain | One phase; final on confirmation; no cancel | Entries inside the parent's value; no separate owner (from memory) | None; a lost key means the name expires | 0.01 NMC, destroyed; renewals cost only a transaction fee; expiry about 36,000 blocks | Miners: a majority miner can steal a registration at reveal or block renewals | 196,023 names, of which 28 real sites (2015) | Maintained, unused; no browser resolves `.bit` |
| **ENS** (2017) | Registry + registrar + resolver contracts; a `.eth` name is an ERC-721 token | One phase (token transfer); no cancel, no delay | Owned by the parent unless "emancipated" by wrapper fuses, and then only until the parent's expiry | None in the protocol; wallet-level only | US$5/year for 5+ characters, rising to $8 under ENSv2; $160 and $640 for 4 and 3 characters | A 5-of-8 Security Council can disable a `.eth` registrar controller; the DAO sets prices; `.eth` ownership itself is "locked" (disputed, see section 11) | About 905,000 `.eth` names and 34 million sub-names (Oct 2026) | Live; ENSv2 on Ethereum since 27 Oct 2026 |
| **Handshake** (2020) | Top-level names only, on its own proof-of-work chain | **Two-phase:** `TRANSFER`, about 48 hours, `FINALIZE`. Owner can `CANCEL`, or `REVOKE` (burns the name) | Ordinary DNS below the top-level name | None, except revoke-and-reauction | Blind second-price auction; a lone bidder pays nothing | Miners | 3.5 million names won, about 115,000 in use (Mar 2022) | Node software last released 1 Jul 2025; its main registrar and marketplace gone |
| **Unstoppable Domains** (2019) | ERC-721 token on Polygon, minted by the company | One phase | Yes | None | One-time fee, "no renewal fees" | The company controls minting and the resolvers everyone uses; it switched off a whole suffix in 2022 | 4 million+ sold (2026) | Company has moved to ordinary DNS |
| **Stacks BNS** (2015; v2 Sept 2024) | Names on Namecoin, then Bitcoin, now NFTs on Stacks | One phase | Yes | None | Namespace-specific price functions | In "managed" namespaces the manager can transfer and burn names | 360,000+ names (Mar 2026) | Live, small |
| **Solana Name Service** | Registry account with owner | One instruction | **Parent owner can transfer a sub-domain without the sub-owner's signature** | None | US$20 one-time for 5+ characters | Parent owners over children | About 275,000 wallets (May 2025) | Renaming its users to get into the ICANN root |
| **GNU Name System** (RFC 9498, Nov 2023) | A zone is a key pair; names are labels inside a zone | No transfer primitive; the parent zone re-delegates | Delegation to another zone's key | None: "Once a private zone key is lost, it cannot be recovered" | Free | Nobody globally; each user chooses their own root | No user numbers found | Maintained (GNUnet 0.27, Mar 2026) |
| **Tor onion names** | The name is the key | Not transferable (RFC 7686) | None | None | Free | Nobody | Large | Human-readable names: only a curated list for SecureDrop is deployed |
| **IPNS / DNSLink** | IPNS: the name is the hash of a key. DNSLink: a DNS TXT record | Not transferable / by DNS | n/a | None / by DNS | Free / a DNS name | Nobody / the DNS | n/a | IPFS's own ecosystem uses DNS for human names |
| **did:plc** (Bluesky, 2022) | One operator keeps a per-identity log of signed operations | n/a (identities, not names) | n/a | **Up to 5 rotation keys in rank order; a higher key can override a lower key's operation within 72 hours** | Free | The directory can refuse service or show a wrong fork; it cannot forge | Tens of millions of accounts (from memory) | Live; governance moving to an association; mirrors exist, no witness specification |
| **Key transparency** (WhatsApp, iMessage; IETF KEYTRANS) | One operator keeps a verifiable directory; auditors or witnesses check it is append-only | n/a | n/a | By the service | Free | The operator, detectably | Billions of entries | Deployed; IETF architecture draft in the RFC Editor queue |
| **Sovrin / Hyperledger Indy** | Permissioned ledger; validators ("stewards") approved by a foundation | n/a | n/a | By governance | Fees to the foundation | The steward set | 22 stewards listed | Dead as a network |

Sources for this table are given system by system below.

### 1.2 ENS in detail

ENS is the largest and most studied system, and the one whose mistakes are best documented.

- **Three-part split.** A registry records who controls each name. A registrar decides who may register under a suffix. A resolver answers lookups. The registrant (owner of the token) is a different role from the registry "owner" (now called manager). After a transfer of the token, the new registrant must call `reclaim` to reset the manager to themselves (https://github.com/ensdomains/ens/blob/c368c07a230f125839966bf6458081a8d0bdaea9/docs/ethregistrar.rst). I did not find a documented scam built on a seller keeping the manager role; I did find a forum case of a user left with only the manager role and no remedy (not verified, https://discuss.ens.domains/t/ens-name-stolen-from-wallet-retrievable/9766). **Lesson for this design:** two roles over one name, of which a transfer moves only one, is a trap. The design avoids it by clearing administrators and managers at transfer. Good. Finding D16 (the old *site* key still controls the content) is the same trap one layer down.
- **Sub-names and "fuses".** In the Name Wrapper a parent can "emancipate" a child by burning `PARENT_CANNOT_CONTROL`, and only after the parent itself is locked with `CANNOT_UNWRAP`. Fuses reset at expiry. A child's expiry cannot exceed the parent's, and only the parent can extend it unless `CAN_EXTEND_EXPIRY` is burned (https://docs.ens.domains/wrapper/fuses). ENSv2 replaced fuses with per-name registries and role-based permissions (https://docs.ens.domains/ensv2/overview). **Lesson:** ENS needed two redesigns to get sub-name independence right, and its answer always bounds the child by the parent's expiry. The design's "independent, for ever, irrevocable" is simpler and stronger for the child; it is harsher on whoever later buys the parent (finding D8).
- **Auction, then rent.** The 2017 registrar was a Vickrey auction with locked deposits. It was replaced in 2019 by a "permanent registrar" with annual rent, which "aims to simplify" registration (ethregistrar.rst above; the date 4 May 2019 is from a search summary). Rent: US$5 a year for 5 or more characters, $160 for 4, $640 for 3; a 90-day grace period; then a 21-day premium that falls from about $100 million. ENSv2 raises the base to $8, cuts grace to 28 days, and stops the name resolving during grace. The stated purpose of fees is "to discourage speculative registration" (https://docs.ens.domains/registry/eth ; https://ens.domains/blog/post/ensv2-eth-pricing-grace-period).
- **Commit–reveal.** The registrar controller requires a commitment, then a wait of at least 60 seconds and at most 24 hours, to stop front-running from the public transaction pool (https://docs.ens.domains/registry/eth).
- **Import of real DNS names.** The DNS owner proves control with DNSSEC and a TXT record; any DNSSEC-signed suffix qualifies (https://docs.ens.domains/dns/tlds). The weakness: a one-time proof goes stale. A 2026 measurement found that 24% of on-chain ENS imports of DNS names are "zombies": the DNS name has changed hands and the ENS link still points at the old owner. The newer "gasless" method, which checks DNSSEC at lookup time, has none (https://arxiv.org/abs/2605.06880). **Lesson for the design's "claim by DNS proof" option:** a proof checked once by witnesses and written to the ledger will rot. Either the proof is re-checked on a schedule and the claim lapses when it fails, or it is checked at lookup time and the ledger is not involved at all.
- **Who can seize.** ENS says `.eth` is locked against the root keyholders (https://docs.ens.domains/dao/proposals/4.10). A 5-of-8 Security Council can cancel proposals and can disable a suffix or a `.eth` registrar controller (https://docs.ens.domains/dao/security-council ; https://docs.ens.domains/dao/proposals/6.33/). ENSv2 contracts are deployed as proxies; I could not confirm who can upgrade them.
- **The weakest link was an ordinary domain.** In September 2022 the DNS name `eth.link`, which gateways depended on, was treated as expired by its registrar and sold; a court order returned it (https://www.theblock.co/post/171001/ethereum-name-service-says-it-has-regained-control-of-eth-link-domain-name).
- **Expiry is itself an attack surface.** "Panning for gold.eth" (IMC 2024) studied 3.1 million names: 241,283 were re-registered by a new owner after expiry, 2,633 payments went to the new owner by mistake, and 91% of re-registrants profited (https://www.securitee.org/files/ens_domains_imc2024.pdf). An earlier study found 22,716 `.eth` names open to hijack through records left behind by previous owners (Xia et al., IMC 2022, https://doi.org/10.1145/3517745.3561469).

### 1.3 Namecoin

- Registration is commit then reveal: `name_new` publishes a salted hash; `name_firstupdate` reveals the name at least 12 blocks later (https://www.namecoin.org/docs/faq/).
- The measured outcome (Kalodner, Carlsten, Ellenbogen, Bonneau, Narayanan, WEIS 2015, https://www.cs.princeton.edu/~arvindn/publications/namespaces.pdf): of 196,023 names, 28 were real sites not also in the DNS. "At least 76% of .bit domains are held by squatters." 4,629 of the 5,374 responsive domains belonged to three squatters. Between 14 and about 250 names ever passed from a squatter to a user. All one- and two-character names were taken. "Namecoin's fees are far too low to deter squatters."
- Mining concentrated. One pool held more than 51% from late 2014 and one reached 75% in a week (Ali, Nelson, Shea, Freedman, USENIX ATC 2016, https://files.usenix.org/s3fs-public/cdn/atc16_paper-ali.pdf). Blockstack left Namecoin for Bitcoin for this reason. Namecoin's own FAQ admits a majority miner could steal a name at reveal.
- The one large public resolver, OpenNIC, voted 13 to 2 to drop `.bit` over malware that could not be attributed to anyone (https://wiki.opennic.org/votings/drop_namecoin).
- **Lessons.** Near-free names are almost entirely squatted, and a squatted namespace does not turn into a market. Commit–reveal does not help against whoever controls ordering outright. A name system with no path into ordinary software has no users.

### 1.4 Handshake: the only prior two-phase transfer, and what it broke

- Handshake transfers are two-phase with a delay: `TRANSFER`, about 48 hours, `FINALIZE`. During the window the owner can `REVOKE`, which burns the name and sends it back to auction: this is the defence against a stolen key (https://hsd-dev.org/protocol/summary.html ; https://handshake.org/files/handshake.txt).
- **The cancellable window broke trustless selling.** A seller could take payment and then cancel. The community had to build a separate protocol that first moves the name into a locking script (https://shakedex.readthedocs.io/en/latest/protocol_deep_dive.html). **This is directly relevant:** the brief asks for both "allow cancellation before finalization" and "atomic domain and payment settlement". Handshake shows these pull against each other. A sale needs a state in which the seller can no longer cancel.
- Reserving names for incumbents (the ICANN root and about 80,000 top sites, claimable by DNSSEC proof) did not prevent collisions with later ICANN suffixes (section 5.4).
- A lone bidder in the auction pays nothing, so most names were free in practice: 3.5 million won, about 115,000 in use (https://www.icann.org/en/system/files/files/octo-034-27apr22-en.pdf).
- The system did not fail technically. It lost its distribution.

### 1.5 Unstoppable Domains, Stacks BNS, Solana Name Service

- **Unstoppable.** "Own forever, no renewal" means squatted names never come back. The company's terms let it "refuse, restrict… or disable" names in its custody and drop a colliding suffix with a refund (https://unstoppabledomains.com/terms). In practice the power sat at the resolver: `.coin` tokens stayed in wallets and stopped working (section 5.4). It became an ICANN-accredited registrar on 14 Aug 2024 (https://domainincite.com/tag/unstoppable).
- **Stacks BNS.** Preorder-then-register is commit–reveal. Namespaces carry price functions "to prevent land grabs" (ATC 2016 paper above). The v2 contract added a one-step "fast-claim" that its own documentation calls "susceptible to front-running", and "managed" namespaces whose manager can transfer and burn names (https://github.com/Trust-Machines/BNS-V2). Its v2 migration was halted because every name would have arrived already expired (not verified, https://forum.stacks.org/t/megathread-bns-upgrade-discussion/14899).
- **Solana Name Service.** A parent owner can transfer a sub-domain without the sub-owner's signature (https://guide.sns.id/print.html). This is the "sub-domain ownership attack" of the brief, shipped as a default. Version 2 records add a check for records "set by a previous owner", the same stale-record problem ENS had.

### 1.6 GNU Name System: the argument that global names are the wrong goal

- RFC 9498 (November 2023, Informational, independent submission: it "does not have IETF consensus") defines names relative to a starting zone that each user or administrator picks. "GNS does not support names that are simultaneously global, secure, and memorable." "Not all GNS names are globally unique." "The design encourages alternative roots and does not expect all deployments to use the same or any specific root zone." (https://www.rfc-editor.org/rfc/rfc9498.html)
- The authors' reasoning, in their 2013 paper: an adversary can enumerate and register every memorable name, so "it is impossible to create a secure, global name system where memorable names are guaranteed to be available for registration by normal users". "A trusted authority in control of name assignments would easily prevent such an attacker", but any authority "implies the possibility of coercion of that authority". And blockchain names do "not contradict Zooko's triangle as their security depends on the adversary not having more computational power than the honest nodes" (Wachs, Schanzenbach, Grothoff, FPS 2013, https://www.net.in.tum.de/fileadmin/TUM/members/wachs/papers/2013-gns-fps.pdf).
- GNS therefore has no first-come race, no squatting of a shared pool, no ledger and no consensus. It also has no transfer and no recovery: a lost zone key is final, and administrators "are advised to pregenerate zone revocations".
- **Lesson.** Their argument applies to this design without change. The design's security rests on "fewer than a third of a chosen set is faulty", which is a different assumption from computing power but an assumption all the same; and nothing in the design stops the first party with a script from taking every memorable name. The project's own earlier decision ("local petnames from day one") is the GNS answer and remains the only one with no squatting problem.

### 1.7 Tor, IPNS: twenty years without a human-readable layer

- `.onion` names are keys and cannot be registered, transferred or revoked (RFC 7686). Tor's naming-plugin proposal 279 has been "Needs-Revision" since 2016 (https://spec.torproject.org/proposals/279-naming-layer-api.html). Tor's own table lists exactly one deployed scheme: `<org>.securedrop.tor.onion`, a list signed by one curator; Namecoin, GNS, ENS and Handshake integrations are "Development" or "Research" (https://onionservices.torproject.org/research/proposals/usability/discovery/onion-names/). The other deployed aids all borrow from the DNS and certificate authorities: the Onion-Location header, and certificates for onion names (CA/Browser Forum ballot SC27v3, Feb 2020; ACME support in RFC 9799, June 2025).
- IPNS names are hashes of keys; records must be republished (DHT peers keep them 48 hours) and lookups "can be slow" (https://docs.ipfs.tech/concepts/ipns/). The human-readable answer is DNSLink, a DNS TXT record, "currently much faster than IPNS" (https://docs.ipfs.tech/concepts/dnslink/).
- **Lesson.** Two of the most technically capable decentralized projects have, after many years, no deployed global human-readable naming of their own. That is evidence about the difficulty, not about their effort.

### 1.8 did:plc: the closest deployed analogue to the design's record

Bluesky's did:plc is not a name system (handles are DNS names). It is the nearest thing in production to "a per-identity log of signed operations with recovery", and its rules are worth copying (https://web.plc.directory/spec/v0.1/did-plc):

- Each identity has 1 to 5 **rotation keys "in order of descending authority"**.
- Every operation is signed by a rotation key and names the previous operation by hash.
- **"a 72hr window during which a higher authority rotation key can 'rewrite' history"**: a higher-ranked key signs a new operation that points at the last operation it accepts; it must arrive within 72 hours of the operation being overridden.
- Overridden operations stay visible for audit.
- The single directory server can deny service or show a wrong fork. It cannot forge operations.

There is no consensus here at all: one operator sequences, everything is signed by the users' keys, and mirrors can check. Bluesky says "We do not expect a single global directory to be the final technical architecture" (https://atproto.com/blog/plc-directory-org). Section 8 uses the rank-and-window rule.

### 1.9 Human names anchored in the DNS: Bluesky and Keybase

- A Bluesky handle is a DNS name, proven by a `_atproto` TXT record or a file at `/.well-known/atproto-did`, checked in both directions against the identity; if the check fails the handle shows as `handle.invalid` (https://atproto.com/specs/handle). The check is repeated, so there are no zombies.
- Keybase gave free permanent usernames and carried identity in proofs posted on accounts and sites the user already had (https://book.keybase.io/account).
- This moves squatting to the DNS, where fees and dispute procedures already exist. It does not end impersonation (reports of domain-squatting extortion on Bluesky in late 2024; not verified).

### 1.10 Transparency logs with witnesses: an alternative to consensus

| System | What it is | What it proves | Source |
|---|---|---|---|
| CONIKS (2015) | A provider's key directory that users and auditors can check | The provider did not show different directories to different people, if someone compares | https://www.usenix.org/conference/usenixsecurity15/technical-sessions/presentation/melara |
| WhatsApp key transparency (Apr 2023) and its auditor (Cloudflare, Sep 2024) | Directory of billions of entries; the auditor checks each update is append-only and cross-signs. Cloudflare appears to be the only auditor | As above | https://engineering.fb.com/2023/04/13/security/whatsapp-key-transparency/ ; https://blog.cloudflare.com/key-transparency/ |
| Apple iMessage Contact Key Verification (Oct 2023) | Same family; clients gossip log heads; "designed to detect" | As above | https://security.apple.com/blog/imessage-contact-key-verification/ |
| Google Key Transparency | Repository archived 11 Oct 2024 | n/a | https://github.com/google/keytransparency |
| IETF KEYTRANS | `draft-ietf-keytrans-architecture-13` (3 Dec 2026) is in the RFC Editor queue; `draft-ietf-keytrans-protocol-06` (2 Nov 2026) is still a working-group draft. Neither is an RFC yet | Without a third party or a gossip channel "the transparency log can present forked views to different users without detection" | https://datatracker.ietf.org/doc/draft-ietf-keytrans-architecture/ ; https://datatracker.ietf.org/doc/draft-ietf-keytrans-protocol/ |
| Witness cosigning (C2SP `tlog-witness`) | A witness remembers the latest head of each log, checks that a new head extends it, and countersigns. It persists before replying. It does not look at the log's contents | No fork without the log operator and a quorum of witnesses colluding | https://c2sp.org/tlog-witness |
| Sigsum | A log plus a named policy: which witnesses, and how many must sign (for example 2 of 3). The production policy `sigsum-generic-2025-1` has 3 witnesses whose operators, its author admits, "all three have the same parent company" | As above | https://www.sigsum.org/docs/ ; https://www.glasklarteknik.se/post/named-policies-for-sigsum/ |
| The public witness network | "experimental / work-in-progress"; the production list is "Not available yet"; 13 witnesses in testing and staging, six of them individuals | n/a | https://witness-network.org/ ; https://witness-network.org/witness-tables/ |

What these give is **detection of a forked history, not prevention, and no protection against the one operator refusing service**. What they need is a single party that orders operations. They are far simpler than consensus. Section 2.3 explains why this is the right comparison for the design, and why the brief's "no centralized administrator" rules it out as the whole answer. Note that the design's witnesses do something different from these witnesses despite the shared word: a C2SP witness does not look at contents; this design's witnesses validate every operation and decide the order.

### 1.11 Consortium ledgers without a token, and how they ended

| Ledger | Model | What happened | Source |
|---|---|---|---|
| **Sovrin** (Hyperledger Indy) | Validators ("stewards") were organisations approved by the Sovrin Foundation under a trust framework; 22 still listed | All paid staff gone by June 2020 after token-funding plans failed. Shutdown notice 8 Feb 2025; reasons given: no new paying users in 2024, regulatory uncertainty, "limited steward participation in governance", and "a $2M debt inherited from the previous Board". Foundation dissolved 21 May 2025. The ledger is "a read-only archive" on a single cloud server with one caretaker | https://sovrin.org/sovrin-foundation-mainnet-ledger-shutdown-likely-on-or-before-march-31-2025/ ; https://sovrin.org/the-sovrin-foundation-has-been-dissolved-but-sovrin-mainnet-remains/ |
| Hyperledger Indy (the software) | | "Very stable" but no node release in 2025 and an unfinished operating-system upgrade (Apr 2026) | https://lf-decentralized-trust.github.io/governance/project-updates/2026/2026-annual-Hyperledger-Indy/ |
| **EBSI** (European Union) | Permissioned Besu chain; validator nodes run by member states | The Commission "will cease providing services for EBSI, starting from February 2026"; it passed to a consortium of about ten member states (EUROPEUM-EDIC). 20 production nodes listed. Real usage volume: not verified. No independent audit found | https://ebsi.eu/about-us ; https://ec.europa.eu/digital-building-blocks/sites/display/EBSI/EUROPEUM-EDIC |
| TradeLens (IBM and Maersk) | Shipping consortium ledger | Discontinued 29 Nov 2022: "the need for full global industry collaboration has not been achieved" | https://www.maersk.com/news/articles/2022/11/29/maersk-and-ibm-to-discontinue-tradelens |
| Diem (Libra) | Permissioned validator association | Assets sold 31 Jan 2022 after regulators objected | https://www.coindesk.com/business/2022/01/31/silvergate-bank-confirms-diem-tech-acquisition/ |
| did:web versus ledger identifiers | did:web puts the document at `https://<domain>/.well-known/did.json` and trusts DNS and TLS; did:webvh adds a signed, hash-chained history and optional witnesses | British Columbia's government is reported to have moved from an Indy ledger to did:webvh in production (not verified) | https://w3c-ccg.github.io/did-method-web/ ; https://blog.identity.foundation/dif-celebrates-v1-0-release-of-did-webvh/ |

**What the governance record teaches about "independently operated validators chosen by a foundation".**

1. **The ledger lives exactly as long as someone pays for the organisation around it.** Sovrin's software worked to the end. What failed was money and the stewards' interest. Its permanent identifiers now sit on one server kept up by one company as a favour.
2. **Volunteers validate; they do not govern.** Sovrin names "limited steward participation in governance" as a cause of death.
3. **The identity community's own direction of travel is away from ledgers** and toward web-hosted, self-certifying logs with optional witnesses (did:webvh, did:plc).
4. **A registry whose names are meant to be permanent needs a plan for the death of its operator set**: at minimum, a published final state that anyone can verify and adopt. Szabo's 1998 "property club" already said this: if the club cheats or fails, "the correct losers can exit the group and reform a new group, inheriting the old titles" (https://nakamotoinstitute.org/library/secure-property-titles/). Because every follower in this design holds the full verified ledger, that exit is available. The design should say so; it is one of its real strengths.
## 2. Does a name registry need consensus at all?

### 2.1 Zooko's triangle and the positions since

| When | Who | Position | Source |
|---|---|---|---|
| 1998 | Szabo, "Secure property titles with owner authority" | A "property club" replicates a title database among members using Byzantine quorums; transfers are signed by the current owner; if the club cheats, "the correct losers can exit the group and reform a new group, inheriting the old titles". **This is the design under review, 28 years early**, including its exit | https://nakamotoinstitute.org/library/secure-property-titles/ |
| 2001 | Zooko Wilcox-O'Hearn | Names can be decentralized, secure, human-meaningful: choose two. (The original essay was later deleted; read via Wikipedia) | https://en.wikipedia.org/wiki/Zooko%27s_triangle |
| 2005 | Stiegler, petname systems | Keys are global and secure; nicknames global and memorable; petnames secure and memorable. "The petname system does indeed embody all three properties", although no single name does | http://www.skyhunter.com/marcs/petnames/IntroPetNames.html |
| 2011 | Swartz, "Squaring the Triangle" | A proof-of-work chain of registrations gives all three. Namecoin followed. (Primary text not reachable in this session; via Wikipedia) | same Wikipedia URL |
| 2013 | Wachs, Schanzenbach, Grothoff | The triangle holds against a strong adversary: blockchain names depend on "the adversary not having more computational power than the honest nodes", and an adversary can register every memorable name first | https://www.net.in.tum.de/fileadmin/TUM/members/wachs/papers/2013-gns-fps.pdf |
| 2015 | Kalodner et al. | Measured: the chain that "squared the triangle" held 28 real sites | https://www.cs.princeton.edu/~arvindn/publications/namespaces.pdf |
| 2023 | RFC 9498 | "GNS does not support names that are simultaneously global, secure, and memorable" | https://www.rfc-editor.org/rfc/rfc9498.html |

Where this leaves the triangle: a ledger makes a name global, secure and memorable **under an assumption about the ledger's operators** (computing power, stake, or here "fewer than a third of a chosen set"). It does not make the name *available*, because nothing stops a first mover taking all the good ones (section 6). So the honest claim for this design is "global, memorable, and secure if fewer than a third of the witnesses fail", not "decentralized" in Zooko's sense of needing to trust nobody.

### 2.2 "The consensus number of a cryptocurrency" and the systems built on it

- **The result.** Guerraoui, Kuznetsov, Monti, Pavlovič and Seredinschi (PODC 2019): "the consensus number of an asset transfer object is 1" when each account has one owner; an account shared by `k` owners "has consensus number k". They add: "we do not address smart contracts, for certain forms of which consensus is indeed necessary" (https://arxiv.org/abs/1906.05574). In plain terms: if only the owner can spend an asset, the validators do not need to agree on a global order. Each owner numbers their own operations, and validators only have to refuse to sign two different operations with the same number.
- **No paper applies this to naming.** I found none. The nearest formal results: an ERC-20 token's consensus number "depends on the number of approved spenders" (https://arxiv.org/abs/2101.05543); an allow-list has consensus number 1 and a deny-list `k`, because proving "not yet taken" needs synchronisation (DISC 2023, https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.DISC.2023.21). Handshake's own FAQ gives the practitioner's version: "Without a global decentralized agreement on the order of registrations, we cannot know whether Alice owns the name or Bob does" (https://handshake.org/faq/). Section 2.3 is therefore my inference from the theorem, not a cited result.

| System | What it does without consensus | State in late 2026 | Source |
|---|---|---|---|
| FastPay (AFT 2020) | Payments by Byzantine consistent broadcast. A double-signing owner makes their own funds "inaccessible". Checkpoints and validator rotation still need agreement | Research | https://arxiv.org/abs/2003.11506 |
| Astro (DSN 2020) | Payments by Byzantine reliable broadcast | Research | https://arxiv.org/abs/2004.13184 |
| **Sui** | Objects with one owner skipped consensus (a "fast path"); shared objects went through it. Known weakness: "equivocations lock the assets" | **Fast path removed.** A change merged on 1 Jan 2026: "Move owned object locking from pre-consensus to post-consensus… Fastpath execution gets disabled". The repository now says "All transactions are sequenced by consensus". (Activation date on the main network: not verified) | https://github.com/MystenLabs/sui/pull/24676 ; https://github.com/MystenLabs/sui/blob/main/crates/sui-types/src/object.md |
| **Linera** | One small chain per owner; single-owner chains need no validator-to-validator messages | **"Linera has ceased operations"** (September 2026). Its main network never launched. The code remains, Apache-2.0 | https://linera.io/ ; https://github.com/linera-io/linera-protocol |
| Pod (2025) | "weaker properties than a total-order broadcast"; no global order | Documentation lists a main network; launch date not verified | https://arxiv.org/abs/2501.14931 |
| CryptoConcurrency (CCS 2023) | Uses consensus only when an owner overspends | Paper | https://arxiv.org/abs/2212.04895 |

The record in 2026 is a caution. The best-funded system built on the idea ran two paths for three years and then removed the consensus-free one. The other went out of business. Neither outcome says the theorem is wrong. Both say that maintaining two paths was not worth it when consensus became fast enough.
### 2.3 Which parts of this brief need a total order, and which do not

This table is my own application of the result in 2.2 to the brief. The rule of thumb: if only one party can validly act on an object at a given moment, that party can number its own operations and the validators only have to refuse a second operation with the same number (consistent broadcast). If two different parties can validly act on the same object at the same moment, and their actions exclude each other, the validators must agree which came first. That is consensus, though only for that object.

| Part of the brief | Who can act on the object at one moment | Needs agreement on order? | Why |
|---|---|---|---|
| Set target, add or remove administrator, set recovery | The owner only | **No** | One writer. The owner's version number orders the operations. A double-signing owner only harms themselves: validators refuse the second |
| One-phase transfer (owner gives, recipient need not accept) | The owner only | **No** | This is exactly the "asset transfer" of the theorem |
| Multi-signature owner, any of the above | `m` of the keys, who must cooperate anyway | **No**, if co-signers agree off the ledger on one operation per version | If they do not agree, the name stalls until they do; that is a `k`-shared account, consensus number `k`, but the owners can settle it among themselves |
| **First registration of a new name** | Anyone | **Yes** | Many unrelated parties compete for one object that has no owner yet. No one's sequence number can order strangers. The only escapes are names that are keys (no competition, no meaning) or a single authority per zone that hands names out (GNS, DNS) |
| **Accept versus cancel** in a two-phase transfer | Owner (cancel) and recipient (accept) | **Yes** | Two parties, two mutually exclusive outcomes, one object. Minimal two-party consensus. The brief's "allow cancellation before finalization" is what forces it. A transfer the owner could not cancel would not need it, but then expiry would (next row) |
| **Accept versus expiry**; recovery finish "at or after" a time | Recipient versus the clock | **Yes** | Validators must agree whether the acceptance arrived before the deadline. Agreeing on time is agreeing on order |
| **Recovery start, owner's cancel, recovery finish** | Recovery keys and owner keys | **Yes** | Two parties with opposed operations on one record |
| Delegated sub-name changes | Parent owner, manager | Mostly no | The parent owner outranks the manager; conflicts can be resolved by rank instead of order, but order is simpler |
| **Marketplace settlement** (name for payment, atomically) | Buyer and seller, two objects | **Yes**, and more | Two objects with different owners change hands together. On one ledger that is a shared-object transaction. Across two ledgers it is fair exchange, which is impossible without a trusted third party or timing assumptions (section 7.5) |
| Rate limits per day, ledger time | Everyone | **Yes** | A global clock is a global order |

**What this implies for the design.**

1. **The design's justification is correct, and narrower than it sounds.** The design says a blockchain is justified because names with transfers "need one agreed order of events among parties who do not trust each other (who registered first; whether accept or cancel came first)". Both examples are real consensus problems. What they need is agreement *per name*, not one order over all names. A total order is the simplest way to get per-name agreement, and it gives ledger time and global limits for free. It is more than the minimum, and at the load a name registry sees, the surplus costs nothing that matters.
2. **A broadcast-based design would not reduce trust.** FastPay-style systems need the same two-thirds of the same validator set. They remove the leader, and with it the leader's power to order and to delay. They do not remove the committee. For this project the gain would be: no leader front-running of updates and transfers by an existing owner (which the version check already prevents), and lower latency (which names do not need). The contested cases above would still need a consensus path. Building two paths, as Sui did, is a large cost; section 2.2 records that Sui itself has since moved to simplify this.
3. **Where it should change the design: nothing in the protocol, one thing in the claims.** The honest sentence is "a name registry with open first-come registration and cancellable transfers needs consensus; this one uses a total order because it is the simplest correct way", not "names need a blockchain". GNS, did:plc and Certificate Transparency (sections 1 and 4) show working name or key registries without one, each by giving something up: global meaning, or the absence of a central sequencer.
4. **The alternative the architect should have on the table** is not FastPay. It is "one sequencer plus witnesses that cosign" (sections 1.10 and 4.1): a single operator orders operations into an append-only log, and independent witnesses sign each log head only if it extends the previous one. Safety against a forked history is as good as with BFT (a fork needs the operator and a quorum of witnesses). Liveness and censorship resistance are worse: the one operator can stall or refuse anyone. The code is far smaller, and there is a public ecosystem of witnesses. The brief's "no centralized administrator" rules it out as the final answer, because the sequencer is exactly that. Streamlet with a rotating leader is, in effect, a sequencer that is replaced every epoch. That is the right way to describe what the design buys with consensus: **not safety, which cosigning also gives, but the absence of one party who can stall or refuse.** And that benefit holds only while fewer than a third of the witnesses collude (finding D7).
## 3. Streamlet as the consensus choice

**A limit to state first.** The paper's PDF (IACR ePrint 2020/088) was blocked in this session, as were the ACM copy and one mirror. The protocol text below is quoted from co-author Elaine Shi's textbook chapter that restates it (https://elaineshi.com/docs/blockchain-book.pdf, chapter 7, "BOOK" below) and from the ePrint abstract page (https://eprint.iacr.org/2020/088). Anything only the paper itself could confirm is marked.

### 3.1 The protocol as published, against the design

| Rule | As published (BOOK ch. 7 unless stated) | The design | Match? |
|---|---|---|---|
| Epochs | "The protocol runs sequentially in synchronized epochs that are 1 second long… every player enters epoch 2 at the same time." The network's maximum delay "is half a second (i.e., half the epoch length)": an epoch is 2Δ | `epoch = now_ms / epoch_ms`; tests use 1000 ms | Yes |
| Leader | "a public hash function H… modeled as a random oracle… epoch e's leader is computed as H(e)" | `witnesses[H(ledger_id ‖ e) mod n]` | Yes. Note the schedule is public for all time: anyone can compute who leads when |
| Propose | The leader extends "(any one of) the longest notarized chain(s) that the leader has seen so far" | Same, plus the silence rule | **Added rule; see 3.5 a** |
| Vote | "Upon receiving the first valid proposal… from epoch e's leader L, vote for the proposed block iff it extends from one of the longest notarized chains it has seen at the time" | Same, plus state validity | Yes; see 3.5 c |
| Notarization | "A collection of at least 2n/3 signatures from distinct nodes on the same block" | `q = ceil(2n/3)` | Yes |
| Finality | "On seeing three adjacent blocks in a notarized blockchain with consecutive epoch numbers, a node can finalize the second of the three blocks, and its entire prefix chain" | Same | Yes |
| Echo | "Although not explicitly stated, we shall make an implicit echoing assumption… upon observing a new transaction or message, a node always echos the transaction or message to everyone else" | "relays each proposal and vote it accepts"; **transactions (operations) are not mentioned** | **Partly: the paper echoes transactions too** (3.5 a, condition 1) |
| Faults and timing | Fewer than n/3 Byzantine; signatures; partially synchronous; consistency "holds no matter what the actual network message delays are" | Same | Yes |
| Liveness | Theorem 8: after the network becomes synchronous, "5 consecutive epochs e, e+1, …, e+4 all with honest leaders" guarantee that "by the beginning of epoch e+5, every honest node's log must grow by at least one new block" | "Liveness needs periods of timely delivery and roughly synchronised clocks" | Yes, loosely stated |
| Crash-only variant | Tolerates a minority of crashes; "notarization require only majority votes. The finality rule is still the same" (http://muratbuffalo.blogspot.com/2020/07/streamlet-textbook-streamlined.html) | Not used | n/a |

The design's reading of Streamlet is faithful. The one omission is the echo of transactions.

**The echo is not optional.** "Skipping the echo mechanism violates the liveness property of the protocol, even in perfect synchrony" (Malkhi, https://malkhi.com/posts/2020/12/what-they-didnt-teach-you-in-streamlet/; proved in the appendix of https://www.di.fc.ul.pt/~bessani/publications/edcc25-minstreamlet.pdf). An implementer tempted to drop it as an optimisation should not.

### 3.2 Known weaknesses

| Weakness | Evidence | Source |
|---|---|---|
| No optimistic responsiveness | A node "must spend a fixed time interval in every epoch, even if it notarizes a block at the beginning". "It still requires timeouts to ensure liveness" | MinStreamlet paper above; https://arxiv.org/abs/2103.00777 |
| Latency | The Simplex paper's comparison table gives Streamlet a confirmation time of 6Δ and an expected time to finality under faults of about 35.6Δ; Simplex about 3 network delays; Jolteon 5. (My copy of the table lost its symbols; treat the units with care) | https://par.nsf.gov/servlets/purl/10476798 |
| Silent leaders | With a third of leaders faulty and 80 ms message delay, expected confirmation: Streamlet 2,880 ms, HotStuff 2,480 ms, Jolteon 1,600 ms, Simplex 400 ms. (From the Simplex authors' own site) | https://simplex.blog/ |
| Message load | "sums up to n³ messages per epoch, even in the case of an honest leader" | Malkhi post above |
| Measured (Bamboo framework, Gai, Farahbakhsh, Niu, Feng, Beschastnikh, Duan, 2021) | Streamlet had "lower-level throughput in all block sizes due to its broadcasting of votes and echoing of messages" and the "worst scalability… results obtained at the network size above 64 are meaningless". It was "immune to the forking attack". Under silent leaders it did worse than HotStuff with fewer than 4 faulty nodes of 32 and better above 4 | https://arxiv.org/abs/2103.00777 |
| Clocks | Streamlet "requires a synchronized clock" (Bamboo). A dissenting view: "any synchronizer that guarantees that epochs become synchronous" suffices (Losa) | https://www.losa.fr/blog/streamlet-in-tla+/ |
| Proof model | One later analysis notes the paper speaks of "periods of synchrony" but proves liveness in the plain "after some time" model | https://shieldedlabs.github.io/zebra-crosslink/print.html |
| Unbounded memory | The published protocol has no pruning of echoed messages. This is my reading of the text; I found no published critique | |

None of this hurts a name registry at 4 to 20 witnesses and a few operations a minute. Section 3.6 shows which limits do matter here.

### 3.3 Is it used, and has it been verified?

- **Production use: one dead chain.** The only deployment found is Themelio (Mel), whose staker nodes ran "the Streamlet consensus protocol (implemented in the `novasymph` crate)"; its own README called the network "far from stable" (https://docs.rs/crate/melnode/0.20.8/source/README.md). The crate was last changed on 27 Sep 2022 and has no licence. Zcash's Crosslink 2 design uses an "adapted-Streamlet" in its analysis text; whether its prototype runs it is not verified. I found no other deployment from 2020 to 2026.
- **No maintained Rust implementation exists.** `aggstam/streamlet_rust` (Apache-2.0, one star, "very minimal codebase", https://github.com/aggstam/streamlet_rust); `mxinden/rust-streamlet` (no licence, 2020, "WORK IN PROGRESS"). The crate named `streamlet` on crates.io is a music player. **The project's implementation will be, as far as I can find, the only maintained Rust Streamlet.** That means no shared bug-finding with anyone.
- **Formal verification:**

| Work | Tool | What was shown | Source |
|---|---|---|---|
| Jaskelioff, Melkonian, Chapman (FMBC 2025) | Agda | A machine-checked proof of **consistency (safety) only**, plus conformance testing of an implementation against the model. MIT licence | https://drops.dagstuhl.de/entities/document/10.4230/OASIcs.FMBC.2025.7 ; https://github.com/input-output-hk/formal-streamlet |
| Losa (blog, Jan 2022) | TLA+ model checking | Safety and a bounded liveness property for the **crash-only** variant, 3 processes, up to 9 epochs. No general proof. Suggests 4 synchronous epochs may be enough, not 5 | https://www.losa.fr/blog/streamlet-in-tla+/ |

  No machine-checked liveness proof exists that I could find. A survey dated 22 Aug 2026 lists only the Agda work for Streamlet (https://arxiv.org/abs/2608.21935). **The Agda work is directly useful:** it tested a real implementation against the verified model. The project could do the same with its sans-IO engine, which is built for exactly this kind of testing. The design's silence rule and state-validity rule are outside what was verified.

### 3.4 The alternatives for a small permissioned set in 2026

Crate versions are from the crates.io API on 23 Dec 2026.

| Protocol | Tolerates | Good-case speed | Rust implementation (crate, version, date) | Licence | State | Who runs it |
|---|---|---|---|---|---|---|
| **Streamlet** | < n/3 Byzantine | Fixed epochs; final after 3 consecutive | None maintained | n/a | Toys | Nobody |
| **Simplex** (Chan and Pass, TCC 2023) | < n/3 | About 3 network delays to confirm; moves on as soon as votes arrive | `commonware-consensus` 2026.11.0 (20 Nov 2026), module `simplex` | MIT OR Apache-2.0 | Marked BETA; no audit found; its variant changes timers and voting in ways "not formally proven secure in the academic paper" (https://layerzero.network/blog/can-simplex-keep-a-secret) | Tempo: "A permissioned committee of validators", 537 ms blocks in Nov 2026 (https://tempo.com/developers/docs/protocol/blockspace/consensus) |
| **Tendermint** | < n/3 | 3 steps plus a fixed commit timeout | `arc-malachitebft-core-consensus` 0.9.0 (2 Dec 2026). The older `informalsystems-malachitebft-*` crates stopped at 0.5.0 | Apache-2.0 | "alpha… not externally audited". Bought by Circle in August 2025; "will remain open source under the Apache 2.0 license" | Circle's Arc. CometBFT (Go, Apache-2.0, v0.40.1 of 5 Dec 2026) runs the Cosmos chains |
| `tendermint` crate 0.41.0 | n/a | n/a | Data types, RPC, light client. **Not a consensus engine** | Apache-2.0 | Maintained | n/a |
| **HotStuff** (three-chain) | < n/3 | 7 delays; responsive; linear messages | `hotstuff_rs` 0.4.0 (29 Dec 2024) | Apache-2.0 in the manifest, no licence file | Stale for two years | Not verified |
| Jolteon / HotStuff-2 | < n/3 | 5 delays (Jolteon) | Inside `aptos-core`, which since 21 Nov 2025 is under a "non-production and non-commercial use" licence. `monad-bft` is GPL-3.0 | **Not permissive** | n/a | Aptos, Monad |
| **Alpenglow** (Solana) | 20% Byzantine plus 20% crashed | One round at 80% agreement | Inside the Agave client; depends on Solana's ledger and runtime crates | Apache-2.0 | Live on Solana since 21 Oct 2026. **Not usable as a library** | Solana |
| DAG protocols (Mysticeti and others) | < n/3 | Built for very high throughput; "on average 10.5 message exchanges" in older designs | Inside Sui, unpublished as a library | Apache-2.0 | n/a | Sui |
| **Raft** (crash faults only) | < n/2 crashed, **zero Byzantine** | One round trip | `openraft` 0.10.2 (30 Nov 2026); `raft` 0.7.0 (7 Mar 2023) | MIT OR Apache-2.0; Apache-2.0 | openraft: Jepsen tests and a simulation fuzzer in its CI; "Upgrades before 1.0.0 may include incompatible changes" | Databend, CnosDB; TiKV |

Sources: https://docs.rs/commonware-consensus/2026.11.0/commonware_consensus/ ; https://github.com/circlefin/malachite ; https://github.com/cometbft/cometbft/releases ; https://github.com/cometbft/tendermint-rs/blob/main/README.md ; https://raw.githubusercontent.com/aptos-labs/aptos-core/main/LICENSE ; https://github.com/category-labs/monad-bft ; https://www.anza.xyz/blog/alpenglow-a-new-consensus-for-solana ; https://raw.githubusercontent.com/anza-xyz/agave/master/votor/Cargo.toml ; https://github.com/databendlabs/openraft/blob/main/README.md.

Notes on the rows.

- **Alpenglow does not fit.** With four witnesses a 20% bound tolerates no Byzantine witness at all (arithmetic). Solana's own proposal concedes it "does not have the 33% byzantine security" (https://github.com/solana-foundation/solana-improvement-documents/blob/main/proposals/0326-alpenglow.md).
- **DAG protocols solve a throughput problem this ledger does not have.** (My inference; no source addresses four to twenty nodes at low load.)
- **Simplex is the natural successor.** It is by one of Streamlet's authors, is nearly as easy to state, proceeds at network speed instead of waiting out a fixed epoch, and has an explicit rule for skipping a silent leader. I found no peer-reviewed machine-checked proof of it either; two hobby repositories exist, one stating that "AI tools generated the proofs".
- **Should Byzantine tolerance be dropped for Raft?** The consortium precedent is mixed. Hyperledger Fabric ran on Raft, which its documentation calls "not suitable to be deployed in such a harsh adversary model" and still "the go-to ordering service choice for production networks"; a Byzantine ordering service arrived only in Fabric 3.0, announced 16 Sep 2024 (https://hyperledger-fabric.readthedocs.io/en/latest/orderer/ordering_service.html ; https://hyperledger-fabric.readthedocs.io/en/latest/whatsnew.html). For this project the answer is no, for a reason specific to it: the brief requires that it "work between independently operated TUR nodes without requiring a centralized TUR administrator". With Raft, **one** compromised or dishonest witness that becomes leader can show different histories to different followers (for example "accept" final for one and "cancel" final for another), and can reorder or drop operations at will. It cannot forge an owner's signature, because followers check those themselves. Byzantine tolerance is what the word "independently" buys.

**Recommendation on the consensus choice.**

| Option | For | Against |
|---|---|---|
| **Keep own Streamlet** (recommended for the prototype) | Smallest rule set. A machine-checked safety proof of the published rules exists. Already being built on a deterministic, testable engine. Performance is irrelevant at this load. No dependency | Nobody else runs it. The project owns every bug. The silence rule and ledger time are outside the proof and need their own tests (3.5) |
| Own Simplex | Better under faults; no fixed wait; natural handling of quiet periods and silent leaders | Slightly more rules; no mechanised proof; a rewrite now |
| `commonware-consensus` | Maintained, permissive, used by a real permissioned network | BETA, unaudited, a large dependency with its own networking and storage opinions; its variant departs from the proved protocol. It must pass the project's licence and review rules, which I have not checked |
| Malachite | Tendermint is the most battle-tested family | Alpha; owned by one company; larger |

The choice of Streamlet is defensible **provided the consensus engine sits behind an interface narrow enough to replace** (propose, vote, finalised block out). The reasons to replace it later would be operational, not safety: behaviour under faulty leaders, and the fixed epoch.

One caution if the project ever switches to CometBFT-style timestamps: two advisories in 2026 hit Tendermint's "BFT time". One (5 Dec 2026) reads: "Weighted median equality bug in BFT time allows sub-1/3 validator to halt the chain" when total voting power is 3k+1 (https://github.com/cometbft/cometbft/security/advisories/GHSA-xhmq-g59g-c4cv). Four equal validators is exactly that case. The design's epoch-number clock has no median and no such bug.
### 3.5 The design's own additions to Streamlet: are they safe?

The design tells the implementer to build Streamlet "EXACTLY" and then adds three things that are not in the paper: a rule for when a leader may stay silent, a clock ("ledger time") read from epoch numbers, and name-state validity as a voting condition. This section is my own analysis of those three. It is reasoning from the published rules, not a citation, and it should be checked against the tests.

**(a) The "propose only when needed" rule. Safe, but as written it never goes quiet. (Finding D5.)**

- *Safety.* A leader that does not propose looks, to everyone else, like a leader whose message was lost. Streamlet's safety proof allows any message to be lost or delayed. So no silence rule can cause two conflicting final blocks. The design's sentence "this restriction cannot affect safety" is correct.
- *The rule does not do what it is for.* The design says a leader proposes "only if it has a pending valid operation OR the longest notarized chain has blocks that are not yet final". Under Streamlet's finality rule the last block of a chain is never final: three blocks with consecutive epochs make the chain final only "up to and including the SECOND of them". Take blocks B1, B2, B3 in epochs 5, 6, 7. B1 and B2 become final. B3 does not. The leader of epoch 8 sees a non-final block and proposes B4. Now B3 is final and B4 is not. This repeats for ever. After the first operation in the ledger's life, every leader proposes in every epoch, and the "endless chain of empty blocks" the rule was meant to stop is back. At one block per second that is about 31.5 million empty blocks a year, each with a notarization, which every follower must download and check.
- *The repair.* Propose only if (1) there is a pending valid operation, or (2) the longest notarized chain has a non-final block **that contains at least one operation**. Then one isolated operation costs three blocks (the block that carries it and two empty ones), and the chain goes quiet with one empty non-final block at the tip. That block is harmless: nothing in it needs finality.
- *Liveness after the repair.* Streamlet's liveness theorem assumes every honest leader proposes. With the repaired rule the theorem still holds for what matters, restated as: "if an operation is pending at every honest witness, it is final after five consecutive honest-leader epochs in a period of timely delivery". Two conditions must hold in the code, and the design does not state either:
  1. **Operations are gossiped between witnesses**, not only proposals and votes. Otherwise an operation handed to one witness waits for that witness's turn as leader, and a Byzantine witness can simply drop it.
  2. **An operation leaves a witness's pending set only when it is in a final block, or when it is invalid against final state.** If a witness drops an operation as soon as it has seen it in a proposal, and that proposal is never notarized, the operation is lost and the next leader, having "nothing pending", stays silent.
- *A side effect that matters more than the saving.* Once the chain can go quiet, a follower can no longer tell "nothing has happened" from "I am being kept from new blocks". See 3.6 and finding D6.

**(b) Ledger time from epoch numbers. Sound against a Byzantine minority, with three conditions. (Finding D12.)**

- *What a minority cannot do.* A witness votes only for a proposal whose epoch is the current epoch by its own clock. A block needs `q` votes. At most `f` of them come from faulty witnesses. So every notarized block's epoch was "now" on the clocks of at least `q − f` honest witnesses (2 of 4 when n = 4). A Byzantine minority cannot push ledger time ahead of honest clocks, and cannot pull it back, because epochs strictly increase along a chain. This is a better property than Tendermint's "BFT time", where by its own design note "any amount of voting power >1/3 may directly control the block timestamp" (https://github.com/cometbft/cometbft/blob/v1.0.1/docs/references/architecture/tendermint-core/adr-071-proposer-based-timestamps.md), and which had two security advisories in 2026 (section 3.4).
- *What a minority can do.* (1) A Byzantine leader can keep an operation out of its own block, so the operation lands in a later epoch. If a deadline falls in between (a transfer's `expires_at`, an operation's `valid_until`), the operation fails. With n = 4 and one faulty witness this costs the victim one epoch in four on average; it is a nuisance, not a break, unless deadlines are set within a few epochs of "now". Clients should never do that, and the engine should refuse a `transfer-start` whose expiry is closer than some minimum. (2) Anyone who can move the clocks of `q − f` honest witnesses moves ledger time. Unauthenticated NTP can be shifted by an attacker on the network path (Malhotra et al., NDSS 2016, https://eprint.iacr.org/2015/1020). Witnesses should use authenticated time (NTS, RFC 8915) from more than one source. This is an operator requirement the design does not list.
- *Condition 1: say which block's epoch is "now".* The design defines ledger time as "the `epoch` of a final block times `epoch_ms`". But operations are checked, and the state hash is computed, when a block is proposed and voted on, which is before it is final. If an implementation reads "the latest final block I know" as the time, two honest witnesses can compute different states for the same block and the state-hash check fails. The only deterministic reading is: **an operation in block B is judged at B's own epoch.** I expect the implementation already does this; the design text should say it.
- *Condition 2: followers should bound the clock.* A follower checks signatures, not time. A colluding quorum could sign blocks with epochs far in the future and so finish a "30-day" recovery in one second. That is already outside the fault model, but it is cheap to make it visible: a follower should refuse, or loudly flag, a block whose epoch is more than a small tolerance ahead of its own clock. Bitcoin has the same kind of rule: a block's time must be less than `MAX_FUTURE_BLOCK_TIME = 2 * 60 * 60` seconds ahead (https://github.com/bitcoin/bitcoin/blob/master/src/chain.h).
- *Condition 3: time stops when the chain is quiet.* With the repaired silence rule, ledger time advances only when someone submits something. That is fine for validity checks, because the next block carries the current epoch. It is wrong for display: a follower that shows "transfer pending, expires in 3 days" from ledger time alone will show a stale countdown. Displays must use `max(ledger time, local clock)` and say which one they used.

**(c) Name-state validity as a voting condition. Standard, with one trap. (Finding D11.)**

- Voting only for blocks whose operations are valid in order, and whose state hash is right, is what every state-machine ledger does. It adds no safety risk as long as validity is a pure function of the chain. Two things break purity in practice: time (see Condition 1) and **signature checking**.
- Ed25519 has edge cases where libraries disagree on whether a signature is valid. "Implementations conformant to RFC 8032 need not agree on whether signatures are valid", which is "unacceptable for any protocol that requires participants to reach consensus on signature validity" (https://zips.z.cash/zip-0215). The test vectors of Chalkias, Garillot and Nikolaenko show 17 libraries disagreeing (https://github.com/novifinancial/ed25519-speccheck). In `ed25519-dalek` 3.0.0, `verify()` "permits weak keys", `verify_strict` rejects them, and batch verification can disagree with single verification (https://github.com/dalek-cryptography/curve25519-dalek/blob/main/ed25519-dalek/README.md). If two witnesses apply different rules, a crafted operation is valid for some and invalid for others. The block that carries it then cannot be notarized, and an attacker can stall the chain at will. **All witnesses and followers must use one fixed verification rule, written into the ledger specification**: either `verify_strict` everywhere and never batch verification, or the ZIP-215 rules through a crate built for consensus (`ed25519-zebra` 5.0.1, 1 Dec 2026; CometBFT has used ZIP-215 since v0.38.0).
- The design computes an operation's id and a block's id from "kind, payload string, signer **and signature**". If non-canonical signatures are accepted, a third party can change the signature bytes of a leader's block without the key, producing a second block id for the same content. Witnesses that see different copies vote for different ids, and the pair looks like leader equivocation. With strict verification this particular attack is closed. A second form remains for multi-signature owners: the same payload signed by keys {A, B} and by keys {A, C} gives two operation ids for one intent, and the design uses the operation id of `transfer-start` as the transfer id. **Recommendation: compute operation ids over the payload only** (which already names the ledger, the name, the epoch and the version), and keep signatures outside the id.

### 3.6 What Streamlet's limits mean for this ledger in particular

| Point | Effect on a name ledger | How serious |
|---|---|---|
| No optimistic responsiveness: one epoch always lasts `epoch_ms` | A transfer is final in about 3 epochs at best (3 s with the test value). Names do not need sub-second finality | Not a problem |
| Finality needs three consecutive notarized epochs | With n = 4 and one witness down, three honest leaders in a row happen with probability (3/4)³ ≈ 42% from any given epoch, so finality takes several epochs more on average. Still seconds | Not a problem |
| Liveness needs clocks within about one epoch | Operators must run authenticated time. A 1 s epoch across continents leaves little margin; 2–5 s is safer for a real deployment | Operator requirement |
| Echo: every witness relays every message | n³ messages per epoch. At n = 4 that is 64, at n = 20 it is 8,000 small messages. Fine up to a few dozen witnesses | Not a problem at this size |
| **More than one third silent stops everything** | With n = 4, `q` = 3: **two** witnesses that withhold votes stop notarization. They can do it selectively (refuse to vote for any block containing one operation, or any operation on one name) while still voting for other blocks. Withholding a vote leaves no evidence. The slowdown is visible; who caused it is not. The design does say that "liveness stops if a third of the witnesses are down". But its next statement, that censoring an operation takes "a majority-of-two-thirds collusion", is too generous to itself: **censoring takes more than one third** (finding D7) | Serious for the claims made; must be corrected in the documents |
| No heartbeat once the chain may go quiet | A follower cut off from honest witnesses keeps a verified but old state, and reports the old owner of a name that has been transferred. Certificates prove a block is final; nothing proves it is the latest (finding D6) | Serious for anyone relying on a lookup |

**Repair for D6.** Do not go back to empty blocks. Have each witness sign, every few seconds, a small statement off the chain: `{ledger, id and height of my latest final block, my clock}`. A follower treats its view as fresh only when it holds such statements from `q` witnesses, all naming a block it has, and all recent. A lookup then reports "owner X, verified as of 14:02:07" or "could not confirm freshness". This is the same idea as the signed tree head with a maximum merge delay in Certificate Transparency and the checkpoint cosignatures in the witness ecosystems of section 4. It costs nothing on the ledger.
## 4. Permissioned without a token: who are the witnesses?

### 4.1 How real tokenless systems choose and replace their operators

| System | Who the operators are | Who chooses and removes them | What clients require | How often the set changes | Source |
|---|---|---|---|---|---|
| **Certificate Transparency logs** | 11 operators on Chrome's list of 22 Dec 2026: Google, Cloudflare, DigiCert, Sectigo, Let's Encrypt, TrustAsia, Geomys, IPng Networks, Microsec, GoDaddy, HARICA | **The browser vendor, alone.** Applicants assert they are "organizationally independent from all existing CT log operators". "The decision to remove logs is made at the Chrome team's discretion." Requirement: "Maintain log availability of 99% or above" | Proofs from at least two "distinct CT log operators as recognized by Chrome" | Often: logs are cut into time shards and retired routinely | https://googlechrome.github.io/CertificateTransparency/log_policy.html ; https://googlechrome.github.io/CertificateTransparency/ct_policy.html ; https://www.gstatic.com/ct/log_list/v3/log_list.json |
| Sigsum | Logs and witnesses named in a published policy file; the production policy `sigsum-generic-2025-1` has 2 logs and 3 witnesses | Whoever writes the policy. **Released policies never change; a stronger one gets a new name** | A quorum named in the policy (for example 2 of 3) | By publishing a new named policy | https://www.glasklarteknik.se/post/named-policies-for-sigsum/ |
| Public witness network | 13 witnesses in testing and staging; "production list: Not available yet" | A project list, by application | Each relying party picks its own subset | Still forming | https://witness-network.org/witness-tables/ |
| Go checksum database | One log run by Google | Google | I found no evidence that the `go` command requires witness cosignatures | n/a | S, https://go.dev/design/25530-sumdb |
| DNS root servers | 13 letters run by 12 organisations | Historically one person (Jon Postel, until 1998). No add/remove process is described. "The number of operators has not changed, although a small number have changed hands" | Any server will do | Almost never | https://www.iana.org/domains/root/servers ; https://www.icann.org/groups/rssac/faq |
| DNSSEC root key ceremony | 7 + 7 "crypto officers" and 7 recovery-share holders, chosen from community volunteers, excluding staff of the organisations that run the root | ICANN's operating arm, from statements of interest | A quorum physically present, about four ceremonies a year | Rarely | https://www.iana.org/dnssec/tcrs |
| Let's Encrypt (ISRG) | One public-benefit corporation | Its board | Trust in one audited operator | n/a | https://www.abetterinternet.org/about/ |
| Matrix, Fediverse | Anyone runs a server | Nobody | Names are scoped to a server (`@user:server`, `@user@example.com`); **there is no global namespace and no consensus** | Constantly | https://spec.matrix.org/latest/appendices/ ; https://docs.joinmastodon.org/spec/webfinger/ |
| XRP Ledger | About 35 validators on a default list | The list's publishers (a foundation and a company) | The default list | By republishing the list | S, https://xrpl.org/docs/concepts/consensus-protocol/unl |
| Sovrin | Organisations approved by a foundation | The foundation | A quorum of stewards | Until the foundation died (section 1.11) | https://sovrin.org/stewards/ |

**What Certificate Transparency teaches.** It is the largest working example of "independent operators, no token, a policy authority".

- **Honest operators fail from hardware and cost, not malice.** One flipped bit made DigiCert's Yeti 2022 log unrecoverable on 30 Jun 2021. Other logs failed from a database rollback, a reused key, a failure to merge entries, an operator that vanished (https://www.agwa.name/blog/post/how_ct_logs_fail). Let's Encrypt is closing its older logs because "annual cloud costs" were "approaching seven figures" (https://letsencrypt.org/2025/08/14/rfc-6962-logs-eol).
- **The remedy is to throw the failed log away.** Certificates are simply logged somewhere else. That remedy does not exist for a name ledger, whose state cannot be thrown away.
- **Removal is unilateral, by a party everyone already depends on** (the browser). There is no vote among operators.
- **Independence is asserted, then enforced by the client's rule** ("two distinct operators"). Sigsum's author admits that the three witnesses of its production policy "all … have the same parent company". Independence claims need the same candour here.

### 4.2 An honest description of this design's trust model

A fair statement, in the words the documents should use:

1. **Somebody chose the witnesses.** Whoever wrote the genesis document did. That party is the system's administrator at the moment of creation, and again every time the set changes, unless the witnesses replace themselves by their own vote, in which case the witnesses are a self-perpetuating board.
2. **The software trusts a list, not a property.** Every follower's copy of the genesis document is the root of trust. Whoever can change which genesis document people install (a website, a package, an update channel) can substitute the whole registry. This is the same position as a browser's root certificate list, and deserves the same care: more than one distribution path, a published hash, reproducible builds.
3. **What fewer than one third of faulty witnesses cannot do:** create two different final histories; give anyone a name without the owner's signatures; alter a past record. Every follower checks this itself.
4. **What more than one third can do, without leaving evidence:** stop the ledger; refuse a particular operation or a particular name indefinitely (finding D7).
5. **What two thirds can do:** rewrite order going forward, front-run, and sign a conflicting history. The last leaves evidence only if someone sees both histories.

   > **Project note.** For a conflicting history the threshold is lower. Two quorums of three among four witnesses overlap in two. So **two** dishonest witnesses of four, if they vote for both sides and the honest two are kept apart, are enough to make two histories final. In general it takes a third or more. Point 3 above is right as it stands. The design and the code use the corrected number.
6. **What any single witness can see:** every operation before it is final. Without commit–reveal that includes every name about to be registered (finding D1).
7. **"Independent" must be shown, not said:** different legal entities, different jurisdictions, different hosting providers, different administrators, and ideally different builds. Four witnesses on one cloud provider are one witness for the purposes of an outage or a court order.
8. **The right comparison is not Bitcoin.** It is a small consortium registry, like the DNS root operators or the Certificate Transparency log operators, with one real improvement over both: every user can verify everything, and can carry the whole registry away if the operators fail (section 1.11, point 4).

"No centralized administrator" in the brief is met in this sense: no single party can alter ownership, and after genesis no single party can stop or censor. It is not met in the sense that nobody chooses. The design's own note says this ("independent operators", not "nobody chooses"). That note should be in the user-facing text, not only in code comments.

### 4.3 Opening membership without a token: why each route is or is not credible in 2026

| Route | State in 2026 | Credible for this ledger? | Source |
|---|---|---|---|
| The baseline result | Without a central authority that vouches for identities, one party can always present many (Douceur, 2002) | This is the wall | S, https://www.microsoft.com/en-us/research/publication/the-sybil-attack/ |
| Proof of personhood by biometrics (World ID) | Banned or restricted in several countries: Spain, temporary ban 6 Mar 2024; Bavaria's regulator ordered deletion procedures 19 Dec 2024; Thailand ordered a halt in Nov 2025 | **No.** A registry cannot depend on a scheme regulators keep shutting down, and one person–one vote among anonymous humans says nothing about whether they will run a reliable server | S, https://www.aepd.es/prensa-y-comunicacion/notas-de-prensa/la-agencia-ordena-medida-cautelar-que-impide-a-worldcoin-seguir-tratando-datos-personales-en-espana ; S, https://www.lda.bayern.de/media/pm/pm2024_08.pdf |
| Proof of personhood by social graph or tests (BrightID, Idena) | The main aggregator retired both in January 2026 | **No.** Marginal | S, https://support.passport.human.tech/stamps/how-to-verify/idena-stamp |
| Each node chooses whom it trusts (Stellar's quorum slices) | A 2019 measurement: "all nodes get stuck after only two nodes fail", both run by the foundation; the designer replied that the foundation "can no longer halt the network" | **Partly.** In practice trust collapses onto a few well-known operators, which is a permissioned set arrived at informally. Safety then depends on everyone's choices overlapping, which nobody verifies | S, https://arxiv.org/abs/1904.13302 ; S, https://www.scs.stanford.edu/~dm/blog/safety-vs-liveness.html |
| A published default list (XRP Ledger) | About 35 validators chosen by two publishers | This is the design's model already | S, https://xrpl.org/docs/concepts/consensus-protocol/unl |
| Proof of work to earn a committee seat (ByzCoin, Solida) | Research designs; safe if the attacker has under about a third of the computing power | **No.** Brings back a scarce resource to be bought and, in practice, a reward to pay for it | https://arxiv.org/abs/1602.06997 ; https://arxiv.org/abs/1612.02916 |
| Proof of stake | Works at scale elsewhere | Excluded by the brief (it is a token) | |
| Admission by the existing witnesses' vote | What consortium chains do | Workable. It is a club. Say so | |

**Conclusion.** Open membership without a token is, as the design already says, an unsolved Sybil problem. Nothing found in 2026 changes that. The credible positions are: a published list with a published admission policy, or no global registry at all.

### 4.4 Changing the witness set: how it is done and how it fails

The design fixes the set in genesis and lists "changing the witness set" as designed only. A fixed set cannot replace a lost key, a retired operator or a compromised machine. So this is the first thing a real deployment needs, and it is where permissioned chains most often stop.

| System | How the set changes | Documented failure mode | Source |
|---|---|---|---|
| CometBFT | The application returns validator updates in block H; they are committed to in H+1; "Height H+2: The validator set change takes effect". No cap on change per block | A duplicate entry makes "block execution… fail irrecoverably" | https://github.com/cometbft/cometbft/blob/v1.0.1/spec/abci/abci++_methods.md |
| Aptos lineage (HotStuff family) | "When a reconfiguration transaction is committed, the current epoch ends." New clients start from an off-chain "waypoint" | Needs the waypoint to be distributed out of band | https://github.com/aptos-labs/aptos-core/blob/main/consensus/README.md |
| BFT-SMaRt | Reconfiguration through "a special client dubbed 'Trusted Third Party'" | That party is an administrator | https://github.com/bft-smart/library/wiki/How-BFT-SMaRt-works |
| Raft | One server at a time | The original membership-change algorithm had "a bug in the dissertation version" (Ongaro, 10 Jul 2015) | https://groups.google.com/g/raft-dev/c/t4xj6dJTP6E |
| Hyperledger Fabric (Raft) | "one node… at a time" | Otherwise the cluster can be "effectively stuck" | https://github.com/hyperledger/fabric/blob/main/docs/source/raft_configuration.md |
| Dynamic Byzantine reliable broadcast (research, 2020) | Without consensus | Needs "more than 2/3 of processes… correct at all times" | https://arxiv.org/abs/2001.06271 |

**Real halts caused by a membership change.**

- Cosmos Hub, 5–6 June 2024, about 4 hours 40 minutes: a check "halts the chain if the number of validators exceeds the `MaxValidators` parameter", triggered when one validator joined and one left in the same block (https://forum.cosmos.network/t/cosmos-hub-v17-1-chain-halt-post-mortem/13899).
- Babylon Genesis, June 2025: "Sending a message that modifies the validator set at the epoch boundary halts the chain" (https://github.com/advisories/GHSA-rj53-j6jw-7f7g).
- Stellar, 15 May 2019, 67 minutes: one validator went down for maintenance while others were unsteady; a configuration failure, not a bug (https://stellar.org/blog/developers/may-15th-network-halt).

**What this means for the design.**

1. The safe pattern is known: a set change is itself an operation on the ledger, signed by a quorum of the current set; it takes effect a fixed number of final blocks later; only one member is added or removed at a time; and the quorum is computed on the set in force for each block. Every follower can then verify the whole chain of sets from genesis.
2. It is the most failure-prone part of every system above. It should be designed and tested on the simulated network before any real witness depends on it, not added under pressure after the first key is lost.
3. **Who may propose a change is the governance question of section 4.2, and the protocol cannot answer it.** If the current witnesses vote, they are a self-perpetuating board. If the genesis author signs, there is an administrator.

### 4.5 Old keys and long-range attacks

- **The attack.** Once the set can change, the keys of witnesses who have left can still sign blocks for the period when they were members. A quorum of such keys, stolen or sold later, can sign a second history branching from that period. Old keys can be sold: "sell old, no-longer-used, private keys on the black market" (https://blog.ethereum.org/2014/11/25/proof-stake-learned-love-weak-subjectivity). A follower that has been online throughout is safe, because it already holds a final block that conflicts. A new follower syncing from genesis sees two validly signed histories.
- **What proof-of-stake chains do, and why it does not transfer.** They bound the danger with a "trusting period" shorter than the time stake stays locked, so that a misbehaving validator "can be detected and punished" (https://github.com/cometbft/cometbft/blob/v1.0.1/spec/light-client/verification/README.md). Here there is nothing to punish with. A trusting period becomes only a hope that keys stay secret for that long.
- **What does transfer** (no source found analyses the tokenless permissioned case; this is reasoning):

| Defence | What it needs | Weakness |
|---|---|---|
| Followers never roll back | Each follower stores its latest final block and refuses any chain that conflicts | Protects existing followers only |
| Checkpoints for new followers | A recent final block id shipped with the software and obtainable from several independent places | Whoever ships the software is trusted. That is already true of the genesis document |
| Key erasure at retirement | A leaving witness destroys its key. Algorand deletes used keys so the chain "cannot be compromised by attacks on old blocks using old keys" (https://dev.algorand.co/concepts/protocol/overview) | Cannot be verified from outside. Forward-secure signatures make it automatic but need a different signature scheme |
| External anchoring | Witnesses publish each checkpoint somewhere old keys cannot rewrite: a public transparency log with its own witnesses (section 1.10), or a proof-of-work chain's timestamps | A dependency on an outside system for audit only, not for operation |

- **Today, with a fixed set,** there are no old keys and the long-range attack does not exist as a separate threat. The equivalent weak point today is the distribution of the genesis document (section 4.2, point 2).
## 5. Name collisions with the real DNS, and the legal side

**This section reports what sources say. It is not legal advice, and I am not qualified to give any.** Marks: "(S)" means taken from a search summary without opening the page; "(M)" means from memory.

### 5.1 The short version

- The demonstration name `mycompany.ai` sits under a real, delegated country-code domain run for the Government of Anguilla. Any software that does not know about this ledger will send that name to the DNS and get the real `mycompany.ai`, with the real owner's certificates and cookies. That is not a risk of confusion. It is a guaranteed second meaning for the same text.
- The second open suffix in the design, `tur`, is the ISO 3166-1 alpha-3 code for Türkiye (https://en.wikipedia.org/wiki/ISO_3166-1_alpha-3; ETH is Ethiopia and AIA is Anguilla in the same table). ICANN's 2026 guidebook treats every alpha-3 code as a country name that "will not be approved" as a top-level domain. So `.tur` cannot be taken by someone else in the DNS under current rules, which helps. It also puts the project in the position ENS is in with `.eth` (Ethiopia's code): using a country's code with no one's permission, with no path to make it official.
- The internet standards body reserved a suffix for exactly this case in 2023: `.alt` (RFC 9476). A name such as `mycompany.tur.alt` cannot collide with anything, now or later.
- Every body that has studied alternative name systems (ICANN's chief technology office in 2022, its security committee in 2023, 2025 and 2026) says the same three things: collisions will happen, names will leak into the DNS, and users will be confused and exploited.
- No court has yet ruled on whether trademark and cybersquatting law reaches blockchain-style names. The cases that came close ended without a ruling on the merits. The law on the people who run nodes is unsettled and, in the United States, has gone badly for participants in three "partnership" cases.

### 5.2 What ICANN and its committees have said

| Document | Date | What it says | URL |
|---|---|---|---|
| Board resolution on `.corp`, `.home`, `.mail` | 4 Feb 2018 | The applications "should not proceed": these strings were already in private use and would collide. Only these three were judged high-risk in the 2012 round | https://archive.icann.org/historical-resolution-tracking-feature/addressing-new-gtld-program-applications-corp-home-and-mail.html |
| SAC113 and the `.internal` reservation | 18 Sep 2020; Board 29 Jul 2024 | The Board "reserves .INTERNAL from delegation in the DNS root zone permanently", for private use | https://www.icann.org/en/board-activities-and-meetings/materials/approved-resolutions-special-meeting-of-the-icann-board-29-07-2024-en |
| OCTO-034, "Challenges with Alternative Name Systems" | 27 Apr 2022 | Lack of coordination "will result in unworkable name collisions". Handshake and ENS made only "unilateral reservations", so "name collisions with the DNS will necessarily occur". Because applications use both systems, "software defects and misconfigurations will result in names leaking from one system to another". "Requiring user intervention to install or configure anything is typically a non-starter" | https://www.icann.org/en/system/files/files/octo-034-27apr22-en.pdf |
| SAC123 | 15 Dec 2023 | Names in alternative systems "regularly leak into the DNS"; software generally sends anything that looks like a domain name to the DNS; ambiguity undermines trust | https://itp.cdn.icann.org/en/files/security-and-stability-advisory-committee-ssac-reports/sac-123-15-12-2023-en.pdf |
| NCAP Study 2 | 5 Apr 2024; Board 7 Sep 2024 | Collision assessment by a Technical Review Team; high-risk strings go on a Collision String List | https://www.icann.org/en/board-activities-and-meetings/materials/approved-resolutions-special-meeting-of-the-icann-board-11-12-2024-en |
| SAC130 | 22 Jul 2025 | The guidebook should say the review team may evaluate "potential collisions with known, widely used alternative naming systems" | https://itp.cdn.icann.org/en/files/security-and-stability-advisory-committee-ssac-reports/sac-130-22-07-2025-en.pdf |
| Technical Study Group on gTLD integrations with alternative naming systems, draft report | 10 Aug 2026 | The same name in both systems is tolerable only when "controlled by the same party". Every name "MUST be under common control". Existing alternative names "must be enrolled and therefore must be at least withheld from the global DNS". No final report found as of 23 Dec 2026 | https://itp.cdn.icann.org/en/files/generic-top-level-domains-gtlds/tsg-gtld-integrations-with-alternative-naming-systems-initial-report-10-08-2026-en.pdf |
| SAC134 | 19 Sep 2026 | "name collisions between different naming systems are inevitable"; "alt-names unpaired with DNS-names creates a new area for significant consumer confusion, exploitation, and abuse"; a name disabled by court order in one system must be disabled in all; anonymity "runs counter to accountability models" | https://itp.cdn.icann.org/en/files/publications/sac134-21-09-2026-en.pdf |

Reading these in order shows the direction of travel. In 2022 ICANN warned. By late 2026 its committees are writing conditions: one party controls the name in both systems, court orders apply in both, and there is a working dispute procedure. A ledger whose stated property is that nobody can disable a name does not meet those conditions and is not meant to.

### 5.3 The standards: special-use names and `.alt`

| Name | Source | What it does |
|---|---|---|
| Special-use framework | RFC 6761 (Feb 2013), https://www.rfc-editor.org/rfc/rfc6761.txt | Reserves `test`, `localhost`, `invalid`, `example`. `localhost` should resolve to loopback |
| `.onion` | RFC 7686 (Oct 2015), https://www.rfc-editor.org/rfc/rfc7686.txt | Applications that do not speak Tor should fail the lookup; DNS servers "MUST respond… with NXDOMAIN"; registrars "MUST NOT register". Old clients may still leak |
| The `.onion` aftermath | IETF Chair, 10 Sep 2015, https://www.ietf.org/blog/onion/ ; RFC 8244 (Oct 2017), https://www.rfc-editor.org/rfc/rfc8244.txt | "Some contention arose"; the process was found "unscalable". RFC 8244 records that there is no agreed way for an outside project to get a suffix reserved. `.onion` was the last one granted to an outside project |
| `home.arpa` | RFC 8375 (May 2018), https://www.rfc-editor.org/rfc/rfc8375.txt | Replaced `.home` because ".home queries frequently leak out" |
| **`.alt`** | **RFC 9476 (Sep 2023, Standards Track)**, https://www.rfc-editor.org/rfc/rfc9476.txt | Reserves `.alt` "as a special-use domain name" to "signify that the name is not rooted in the global DNS". It "defines neither a registry nor a governance model for the .alt namespace". Queries "will undoubtedly leak into the global DNS", where they get NXDOMAIN. Existing projects with pseudo-TLDs "are recommended to move under the .alt pseudo-TLD, but this is not a requirement" |
| `.gns.alt` | RFC 9498 (Nov 2023), https://www.rfc-editor.org/rfc/rfc9498.html | The GNU Name System says `.gns.alt` SHOULD be used where confusion with DNS is possible. GNUnet keeps an informal first-come list of `.alt` labels at https://gana.gnunet.org/dot-alt/dot_alt.html, which states it is "not in any way associated with or sanctioned by the IETF or ICANN" |

What `.alt` gives: a suffix that will never be delegated, that standards-aware resolvers need not look up, and that tells a reader "this is not DNS". What it does not give: uniqueness of the label under it (nobody stops a second project using `tur.alt`), browser support (browsers will not treat it as a web address without help), or any legal status.

### 5.4 What happened to earlier alternative suffixes

| Suffix | What happened | Source |
|---|---|---|
| `.eth` (ENS) | ETH is Ethiopia's alpha-3 code. The 2026 guidebook says strings that are "an alpha-3 code listed in the ISO 3166-1 standard" "will not be approved" (§7.5.1). ENS wrote on 12 Nov 2025 that `.eth` is in an administrative "no-mans-land" needing an ICANN policy change, and considered a `.ens` brand domain. ENS Labs told ICANN on 16 Mar 2026 that it "has committed not to create additional TLDs outside ICANN". Whether ENS applied in 2026: not verified | https://newgtldprogram-2026-agb.icann.org/en/11-module-7-string-and-application-evaluation-procedures.html ; https://ens.domains/blog/post/icann-84-gtld |
| `.coin` (Unstoppable Domains) | Withdrawn in October 2022 after the company found that Emercoin had issued `.coin` names since 2014: "we weren't aware of this naming collision". Buyers got three times their money in credit; the names "will no longer work". About 117,000 names (S) | https://domainnamewire.com/2022/10/18/unstoppable-domains-kills-coin-in-the-name-of-wallet/ |
| `.wallet` (Unstoppable versus a Handshake holder) | Unstoppable sued Gateway Registry in July 2022; Gateway shut down; dismissed with prejudice in 2023 (S). The Handshake owner's own suit was dismissed as moot on 6 Jan 2025 after Unstoppable promised not to sue. **No court ruled on whether anyone can own trademark rights in a suffix** | https://domainnamewire.com/2025/01/06/court-dismisses-wallet-lawsuit/ |
| Unstoppable's suffixes and the 2026 round | Unstoppable did not apply for `.crypto`, `.wallet`, `.nft`, `.x`, `.dao`, `.blockchain` and others, saying ICANN's integration rules "would require every name in an integrated namespace to be registered in the DNS and paid for", affecting more than 4 million names. It is refunding buyers of some suffixes | https://domainnamewire.com/2026/08/26/unstoppable-domains-new-tlds/ |
| Handshake top-level names | ENS Labs asserts that Handshake auctioned `.music`, `.kids` and `.hotel`, that ICANN later delegated `.music`, and that "the conflicts are unresolved". This is an advocacy document | https://www.icann.org/en/public-comment/proceeding/name-collision-procedure-documentation-29-01-2026/submissions/urbelis-alexander-16-03-2026 |
| Two-letter suffixes | Brave resolves `.crypto`, `.nft`, `.x`, `.wallet`, `.sol` and others as alternative names, and refuses `.hi` and `.go` because two-letter strings are reserved for country codes (wiki edited 26 Jan 2026) | https://github.com/brave/brave-browser/wiki/Web3-Top-Level-Domains |

Lessons. (1) A company that controlled its whole system still had to kill a suffix with about 117,000 names in it when a collision surfaced. A ledger with no administrator could not do even that. (2) A browser that is friendly to alternative names refuses two-letter suffixes outright. `ai` has two letters.

### 5.5 The 2026 round of new top-level domains

| Item | Fact | Source |
|---|---|---|
| Guidebook | Published 16 Dec 2025 | https://www.icann.org/en/blogs/details/a-year-of-progress-on-the-path-to-opening-the-2026-round-of-new-gtlds-22-12-2025-en |
| Application window | 30 April to 12 August 2026 | https://www.icann.org/en/announcements/details/icann-2026-round-closes-with-more-than-1600-new-gtld-applications-13-08-2026-en |
| Fee | "USD 227,000 per application"; a mitigation plan for a high-risk string is estimated at a further USD 100,000–150,000 | https://newgtldprogram-2026-agb.icann.org/en/7-module-3-application-submission.html |
| Reveal Day | 7 Oct 2026: 1,615 applications, of which 333 brand | https://icann.org/en/announcements/details/icann-reveals-2026-round-applications-for-new-generic-top-level-domains-07-10-2026-en |
| String Confirmation Day | 17 Nov 2026: 1,610 proceeding, 226 contention sets; objections open until 16 Mar 2027 | https://www.icann.org/en/announcements/details/icann-confirms-2026-round-applications-input-and-objections-period-begins-17-11-2026-en |
| Collision rules | Every applied-for string is assessed for collisions "before being approved for contracting and delegation" (§7.7). All one- and two-letter ASCII strings are blocked. The assessment uses root-server query data. Interisle was chosen as assessor (announced 21 Dec 2026); no high-risk list is published yet | https://newgtldprogram-2026-agb.icann.org/en/11-module-7-string-and-application-evaluation-procedures.html ; https://circleid.com/posts/icann-selects-interisle-to-assess-name-collision-risks-in-2026-new-gtld-round |
| Did alternative-namespace operators apply? | Unstoppable: not for its own suffixes (above); it is back-end provider for Telegram's `.gram` and others. `.sol`, `.sui`, `.dao`, `.btc`: reported by trackers only, **not verified**. D3 and Freename: nothing verified. I could not query ICANN's list by string | https://domainnamewire.com/2026/08/26/unstoppable-domains-new-tlds/ |

What it means here: any project-specific suffix that is an ordinary word of three or more letters could be applied for by a stranger in a later round, and ICANN's collision test looks at DNS query volume, not at who was using the word first elsewhere. The two safe classes are `.alt` names and strings ICANN's own rules block (alpha-3 country codes among them).

### 5.6 What software does with such names

- **Unaware software asks the DNS.** OCTO-034 §5.2, SAC123 and RFC 9476 §4 all say so (sources above). For a made-up suffix the answer is "no such name" and the query leaks who is asking for what. For a name under `.ai` the answer is the real domain. I found no published write-up of that exact case; it follows from the mechanics and is my inference.
- **The web's security model is keyed on the DNS name.** Certificates, cookies and the same-origin rule all take the host name as the identity. SAC123 notes that the coherence of DNS names "formed the basis of the authenticity test in… TLS". If a gateway shows a ledger name in the address bar under the same text as a real domain, the browser will mix the two sites' cookies and storage, and no public certificate authority will issue a certificate for the ledger's version.
- **Address bars.** Chrome treats input with an unknown suffix as a search unless it looks like a URL (S, https://chromium.org/user-experience/omnibox). Firefox decides by the Public Suffix List (S, https://bugzilla.mozilla.org/show_bug.cgi?id=1080682). SAC134 notes that alternative names are "rejected by Public Suffix List (PSL) policy". Safari: not verified.
- **`*.localhost`.** The W3C Secure Contexts text treats `localhost` and `*.localhost` as trustworthy only where the browser guarantees the name "never resolves to a non-loopback address" (https://www.w3.org/TR/secure-contexts/). Chrome and Firefox hard-wire this; Safari historically did not (S, https://bugs.webkit.org/show_bug.cgi?id=160504). This is the path the earlier evaluation recommended for the local gateway, and it is unaffected by the choice of suffix.
- **Native support.** Brave still resolves ENS, Unstoppable and Solana names through remote providers, with an "Ask" default (wiki above). Opera in 2026: not verified. Even browsers have leaked such names: Brave sent `.onion` lookups to the ordinary DNS until a fix disclosed on 19 Feb 2021 (S, https://portswigger.net/daily-swig/brave-browsers-tor-feature-found-to-leak-onion-queries-to-isps).

### 5.7 The status of `.ai`

| Item | Fact | Source |
|---|---|---|
| What it is | The country-code domain of Anguilla. The IANA record (updated 17 Nov 2026) names the Government of Anguilla as manager; registration data is served from Identity Digital's systems | https://www.iana.org/domains/root/db/ai.html |
| Operator change | Identity Digital's agreement was announced in October 2024 (S); its own post of 26 Nov 2024 calls it the "new stewards of .ai", overseen by the government. Five-year agreement. The January 2025 migration date and the revenue share: not verified | https://identity.digital/newsroom/identity-digital-and-anguillan-partnership-strengthens-ai-while-supporting-local-growth ; https://domainnamewire.com/2024/10/15/identity-digital-inks-ai-domain-deal-with-anguilla/ |
| Size and money | Over one million registrations in January 2026. US$80 million in January–July 2026, "47.5 per cent of all government revenue" | https://jamaica-gleaner.com/article/business/20261009/anguillas-ai-domain-registration-earns-us80m-year-date-more-all-taxes |
| Price | Reported rise to US$160 for two years from 5 Mar 2026 (S) | https://domainnamewire.com/2026/02/02/ai-domain-name-prices-going-up-20/ |
| Disputes | WIPO lists the UDRP as the dispute policy for `.ai` | https://www.wipo.int/amc/en/domains/cctld/ai/index.html |

So a look-alike `.ai` registry would be issuing free copies of a product that a government sells for close to half its revenue, to people who may not be the holders of the real names. I found no commentary on that exact situation, because, as far as I could find, nobody has done it with a delegated country-code suffix. That absence is itself information.

### 5.8 Trademark, cybersquatting and the people who run nodes

**Trademark and cybersquatting.**

| Point | What sources say | Source |
|---|---|---|
| UDRP | Binds by registrar contract. A law-firm note of 7 Mar 2022: blockchain domains "are not subject to… UDRP"; their distributors "do not empower themselves to transfer ownership"; a court might order a service to disable a link. ICANN's 2026 study-group draft says it is "not immediately obvious" how the UDRP could work for such names | https://s3.amazonaws.com/cdn.kelleydrye.com/content/uploads/pdf-snapshots/unauthorized-blockchain-domain-names-whats-a-brand-to-do-20260112095140.pdf |
| What operators offer instead | ENS (1 May 2025): it "cannot simply revoke or reassign a name"; it offers contact, a pre-registration scheme and blocking at its own gateway. Unstoppable keeps a protected-brand list (S) | https://ens.domains/blog/post/how-ens-is-rethinking-brands-and-ip-in-web3 |
| US Anticybersquatting Act | A "domain name" is a designation "registered with or assigned by any domain name registrar, domain name registry, or other domain name registration authority as part of an electronic address on the Internet" (15 U.S.C. §1127). Commentary calls it "far from clear" that blockchain names fit (S). **I found no court ruling on the point** | https://www.law.cornell.edu/uscode/text/15/1127 |
| *Yuga Labs v. Ripps* (9th Cir., 23 Jul 2025) | NFTs are "goods" under the Lanham Act. The cybersquatting claim concerned ordinary DNS domains | https://cdn.ca9.uscourts.gov/datastore/opinions/2025/07/23/24-879.pdf |
| *True Names v. GoDaddy* (D. Ariz., 2022) | A preliminary injunction returned `eth.link` to ENS after the DNS registration lapsed (S for the final outcome). The dispute was about an ordinary DNS name that ENS depended on | https://law.justia.com/cases/federal/district-courts/arizona/azdce/2:2022cv01494/1309358/77/ |
| Courts reach the lookup layer when they cannot reach a registry | France: 2024 orders against the Google, Cloudflare and Cisco resolvers, appeals reported rejected in March 2026 (S). Germany: Quad9 held not liable on appeal in Dresden, December 2023; finality disputed (S). US: the *Ooki DAO* order bound "any third party providing web-hosting or domain-name registration services" | https://torrentfreak.com/google-cloudflare-cisco-lose-pirate-site-dns-blocking-appeal-in-france/ ; https://quad9.net/news/blog/quad9-turns-the-sony-case-around-in-dresden/ ; https://www.cftc.gov/PressRoom/PressReleases/8715-23 |

**People who run nodes (holdings only).**

| Case or rule | Holding | Source |
|---|---|---|
| *CFTC v. Ooki DAO* (N.D. Cal., default judgment, June 2023) | The DAO is a "person" and an unincorporated association | https://www.cftc.gov/PressRoom/PressReleases/8715-23 |
| *Sarcuni v. bZx DAO* (S.D. Cal., 27 Mar 2023) | Plausibly a general partnership; "every DAO tokenholder was plausibly a partner". Pleading stage | https://www.fenwick.com/insights/publications/the-legal-landscape-for-daos-key-lessons-from-lido-dao-and-ooki-dao |
| *Samuels v. Lido DAO* (N.D. Cal., Nov 2024) | General partnership adequately alleged; investors that "took an active role" stayed in the case | same Fenwick URL |
| *Van Loon v. Treasury* (5th Cir., 26 Nov 2024) | Immutable smart contracts "are not property because they are not capable of being owned". The court contrasts contracts that someone can change | https://www.ca5.uscourts.gov/opinions/pub/23/23-50669-CV0.pdf |
| Roman Storm (S.D.N.Y., 6 Aug 2025) | Convicted of conspiracy to operate an unlicensed money-transmitting business; jury hung on the other counts; retrial reported for April 2027 (S) | https://www.mayerbrown.com/en/insights/publications/2025/08/the-tornado-cash-trials-mixed-verdict-implications-for-developer-liability |
| *Lockheed Martin v. Network Solutions* (9th Cir., 1999) | A registrar's "rote translation service does not entail the kind of direct control and monitoring required" for contributory trademark infringement | https://law.resource.org/pub/us/case/reporter/F3/194/194.F3d.980.97-56734.html |
| 47 U.S.C. §230(e)(2); 17 U.S.C. §512 | Section 230 does not "limit or expand any law pertaining to intellectual property". Section 512 covers copyright only. Neither shelters a trademark claim | https://www.law.cornell.edu/uscode/text/47/230 ; https://www.law.cornell.edu/uscode/text/17/512 |

Two observations, both for a lawyer to test. First, the partnership cases turned on people who jointly ran something for profit with tokens. This ledger has no token and no profit, which is a real difference; but four named operators who jointly decide which registrations become final are much easier to find and to describe as acting together than ten thousand token holders. Second, the design gives a blocking minority of witnesses the practical power to refuse an operation (finding D7). A system whose operators *can* refuse a registration may be asked why they did not. *Lockheed* helped a registrar that had no "direct control and monitoring"; *Van Loon* helped because nobody could change the contracts. Witnesses can.

**European rules.** EUR-Lex returned empty pages in this session; quotations are from an unofficial mirror and should be checked against https://eur-lex.europa.eu/eli/dir/2022/2555/oj and https://eur-lex.europa.eu/eli/reg/2022/2065/oj.

| Rule | What it says | Why it may or may not touch this ledger |
|---|---|---|
| NIS2, Art. 6(19)–(22) | DNS is "a hierarchical distributed naming system which enables the identification of internet services and resources". A TLD name registry is "an entity which has been delegated a specific TLD". Registration-service providers are covered too (https://www.nis-2-directive.com/NIS_2_Directive_Article_6.html) | "Has been delegated" points at the ICANN root. I found no commentary on alternative naming systems. Open |
| NIS2, Art. 3(1)(b) and Art. 28 | TLD registries and DNS service providers are essential entities "regardless of their size". Registries must keep accurate registrant data (name, e-mail, telephone) and answer lawful requests "within 72 hours" (https://www.nis-2-directive.com/NIS_2_Directive_Article_28.html) | If it applied, a registry of bare keys could not comply |
| Digital Services Act, recitals 28–29 | Lists "DNS services and resolvers, top-level domain name registries, registrars" as mere-conduit intermediaries (https://www.eu-digital-services-act.com/Digital_Services_Act_Preamble_21_to_30.html) | Conduit status brings an exemption and some duties (contact point, acting on orders) |
| eIDAS 2 (Regulation 2024/1183), Arts. 45k–45l | "Electronic ledgers" are a trust service; only *qualified* ledgers, run by qualified providers, get the legal presumption. Implementing Regulation 2025/2531 of 16 Dec 2025 sets standards (S, https://eur-lex.europa.eu/eli/reg_impl/2025/2531/oj) | Do not describe this ledger's history as legal evidence |
| MiCA, Art. 2(3) | Excludes crypto-assets that are "unique and not fungible"; a supervisors' factsheet mentions domain names as an example but warns that series can fall in scope (S, https://www.esma.europa.eu/sites/default/files/2025-10/Updated_Joint_ESAs_Factsheet_on_crypto-assets_FI_EN.pdf) | Becomes a live question the day there is a marketplace |
| **GDPR: EDPB Guidelines 02/2025 on blockchain, final version 2.0, adopted 7 Jul 2026** | ¶26: public keys of natural persons "qualify as personal data" if identification is reasonably likely. ¶42–44: nodes with "decisive influence" may be controllers or joint controllers; the Board "strongly encourages the establishment of a consortium or any other type of legal entities among the nodes". ¶48, 102–104: "it is not advisable to store personal data on the blockchain"; erasure "must be complied with by design". ¶120: if there is no way to delete or anonymise, "no personal data should be stored on the chain" (https://www.edpb.europa.eu/system/files/2026-07/edpb_guidelines_202502_blockchain_v2_en.pdf) | **The most directly relevant text found.** The ledger stores owner keys and a permanent history by design (D19). A name such as `firstname-lastname.tur` is personal data on its face |

### 5.9 Questions for a lawyer

1. Which country's law governs a ledger run by witnesses in several countries, and where can each witness and the project owner be sued or prosecuted?
2. Do the witnesses, by jointly running the ledger, form a general partnership or unincorporated association with joint liability (*Sarcuni*, *Lido*, *Ooki*)? Would a company, a foundation, or the consortium the EDPB encourages change that?
3. Does it matter that witnesses can, in practice, refuse or delay an operation (*Van Loon*'s changeable-versus-unchangeable distinction; *Lockheed*'s "direct control and monitoring")?
4. Is registering names under a real delegated suffix such as `.ai` actionable by the Government of Anguilla, its registry operator, or the holders of the identically named real domains (passing off, unfair competition, misrepresentation)? Does it change the answer if this is done only in a demonstration?
5. Are these names "domain names" under 15 U.S.C. §1127, and is the ledger or its witness set a "domain name registration authority"? If so, do in rem actions and the registrar safe harbour apply?
6. What trademark complaints procedure should exist, given that the UDRP does not bind the ledger? Does ignoring a specific notice create contributory liability?
7. If a court orders a name disabled or transferred, who must comply, and what follows if the protocol cannot do it?
8. Can software that resolves these names be ordered to block them, as DNS resolvers have been in France and Italy? How should the project prepare?
9. Is the project, a witness, or a gateway operator a "TLD name registry", a "DNS service provider" or a registration-services entity under NIS2? If so, what follows for Article 28 data, security rules and an EU representative?
10. Does a witness qualify as a mere conduit under the Digital Services Act, and what duties apply?
11. Are names, owner keys and transfer history personal data? Who is controller or joint controller? What lawful basis applies?
12. How can erasure and rectification be met on an append-only ledger? Is keeping only hashes or keys on the ledger enough under the July 2026 EDPB text?
13. Must witnesses screen registrants against sanctions lists? Does knowingly finalising a listed person's registration create exposure?
14. If names are sold, are they crypto-assets under MiCA, is escrow money transmission, and do consumer withdrawal rights apply?
15. Who is liable when someone is deceived because the same text resolves differently in the DNS and on the ledger? Can licence terms or warnings limit that?
16. Would using `.alt`, or a suffix that can never be delegated, materially reduce the exposure in questions 4, 5 and 15?
17. Is the use of a country's ISO alpha-3 code as a suffix a problem in itself?
18. Does describing the ledger's history as "permanent" or as proof of ownership create obligations, given that only qualified ledgers get a statutory presumption in the EU?
## 6. Anti-squatting without fees

### 6.1 What happened wherever names were free or cheap

| System | Price | Outcome | Source |
|---|---|---|---|
| Namecoin | About 0.01 NMC, renewals nearly free | Of 196,023 names, 28 real sites. "At least 76% of .bit domains are held by squatters." Three squatters held 4,629 of the 5,374 responsive domains. All one- and two-character names taken. At most about 250 names ever passed from a squatter to a user: **cheap names did not create a market, only a hoard** | https://www.cs.princeton.edu/~arvindn/publications/namespaces.pdf |
| Handshake | Auction; a lone bidder pays nothing | 3.5 million names won, about 115,000 in use (March 2022) | https://www.icann.org/en/system/files/files/octo-034-27apr22-en.pdf |
| Unstoppable Domains | One-time fee, no renewal | 4 million+ sold. Squatted names never return. In 2026 the seller called it a craze | https://domainincite.com/31583-unstoppable-focuses-on-proper-domains-admits-crypto-was-craze |
| ENS | US$5 a year (now $8) | Squatting persists: "thousands" of squatted names (Xia et al., IMC 2022); active typosquatting (eCrime 2024, https://arxiv.org/abs/2411.00352). Buterin in 2022: $5 a year lets speculators hold high-value names, and open-ended ownership of a finite resource is "incompatible with fairness across long time horizons" | https://vitalik.eth.limo/general/2022/09/09/ens.html |
| ENS, the other side of rent | Expiry | 241,283 names re-registered by a new owner after expiry; 2,633 payments went to the new owner by mistake; 91% of re-registrants profited | https://www.securitee.org/files/ens_domains_imc2024.pdf |
| GNS | Free | No squatting of a shared pool, because there is no shared pool | section 1.6 |
| Bluesky handles | The price of a DNS name | Squatting is exported to the DNS, with its fees and dispute procedures | https://atproto.com/specs/handle |
| **This design as written** | Free, perpetual, 5 a day per key | Not yet run. Nothing in the record above suggests a different outcome from Namecoin's | |

The Namecoin result deserves weight because it is the closest precedent: a first-come, almost-free, global namespace. Four years after launch, all but 28 of its 196,023 names were unused, squatted, broken, or copies of ordinary websites.

### 6.2 The options and their records

| Option | Record | Compatible with "no proprietary token"? | Compatible with "payments not mandatory"? | Works on a ledger with no payment asset? |
|---|---|---|---|---|
| **Annual fee or rent** | The only mechanism with a long record of returning names to circulation (DNS, ENS). Too low a fee fails (Namecoin). Expiry brings its own thefts (ENS) | Yes, if paid in ordinary money | The brief says payment must not be mandatory "for ordinary transfers". It does not say registration must be free. **The owner should decide this explicitly** | Only if someone off the ledger collects it. That someone is a registrar. See 6.3 |
| **Auction** (Vickrey, as early ENS and Handshake) | ENS dropped it after two years for a simple rent. In Handshake a lone bidder pays nothing, so it filtered nothing for most names | Needs a currency to bid in | Mandatory by nature | No |
| **Harberger-style** (owner declares a price, pays a tax on it, must sell at it) | Never deployed for names. Buterin rejects the plain form: a forced sale could hand a well-known name to a scammer. His alternative (a recurring fee of about 0.5% of the highest standing bid) was not adopted; four years later ENS only raised $5 to $8 | Needs a currency | Mandatory | No |
| **Proof of DNS control** for names that mirror DNS names | ENS import (DNSSEC + TXT), Bluesky handles, ACME certificate issuance. Works. Goes stale unless re-checked: 24% of on-chain ENS imports are "zombies" (https://arxiv.org/abs/2605.06880) | Yes | Yes | Yes, but witnesses must each check the DNS, and must re-check |
| **First come, with rate limits** | The design's placeholder. Per-key limits are defeated by making keys (Douceur 2002: without a central authority, cheap identities cannot be bounded, S, https://www.microsoft.com/en-us/research/publication/the-sybil-attack/) | Yes | Yes | Yes, and it does not work |
| **Proof-of-work stamp per registration** | GNS uses proof of work for zone revocation "to prevent flooding attacks" (RFC 9498). Hashcash-style stamps price bulk registration in electricity | Yes | Yes | Yes. Weak: a squatter with a graphics card outbids a person with a phone by orders of magnitude. It raises the cost of a million names; it does not protect any one good name |
| **Renewable lease with a liveness requirement** (free, but the owner must sign a renewal every year or two) | Namecoin's expiry was this, in effect. It clears dead and lost names. It did not deter squatters, who script the renewal | Yes | Yes | Yes |
| **Lease with an activity requirement** (the name must point at a reachable site) | No clean precedent. "Use" is easy to fake with a parked page, as DNS parking shows. Kalodner et al. had to classify parked pages by hand | Yes | Yes | Needs witnesses to judge content. Not recommended |
| **Vouching** (an existing member, or a witness, sponsors each registration, with a quota) | This is how invitation systems and, in effect, registrars work. Quality depends entirely on the vouchers. Concentrates power in them | Yes | Yes | Yes |
| **No global names at all** (petnames, GNS) | Solves squatting completely. Gives up global meaning | Yes | Yes | Needs no ledger |

### 6.3 What this adds up to

1. **Without cost or scarcity of some kind, an open first-come namespace is taken by scripts.** I found no counter-example. The design says its limit is "trivial to get around"; the evidence says the consequence is not a risk but the expected outcome.
2. **Three mechanisms are compatible with both of the brief's constraints and have a working record:**
   - **Proof of DNS control**, for names that mirror DNS names. This also removes the collision problem of section 5 for those names, because the ledger name and the DNS name then have the same holder, which is the condition ICANN's 2026 study group sets ("under common control"). It must be re-checked on a schedule, and the claim must lapse when the check fails.
   - **A renewable lease**: free, but lapsing unless the owner signs a renewal within a period. It does not stop squatters. It does stop the namespace filling permanently with lost keys and abandoned names, it bounds state growth, and it gives a future policy something to act on. It must be designed with ENS's lesson in mind: a lapsed name must stop resolving for a grace period before anyone else can take it, and clients must be told the owner changed.
   - **Witness-sponsored registration with quotas**: each witness may admit a number of registrations per day and applies its own admission rule (an invitation, a small payment in ordinary money, a DNS proof, a proof-of-work stamp). The ledger records which witness sponsored which name.
3. **The third is what the design already has, unnamed.** With no fee and a per-key limit that does not bind, the real limiter is each witness's rate limiter on connections. Witnesses already decide who gets through. Naming that role ("sponsor" or "registrar") makes it accountable, lets witnesses compete on policy, and gives the system the same shape as the DNS: a registry (the ledger) and registrars (the witnesses). It is a less romantic description than "no administrator". It is the accurate one.
4. **Recommendation for the prototype:** add expiry-with-renewal to the record now (a field and two rules), because retrofitting expiry onto names sold as permanent is not possible: Unstoppable's "no renewal fees" names can never be reclaimed. Keep the rate limit, but count it per sponsoring witness, not per key. Leave the choice among fee, DNS proof and vouching to the owner as policy, and write down that the choice has not been made.
5. **For names under an open, project-specific suffix there is no known mechanism that is free, open to everyone, and squat-resistant.** That is the GNS authors' impossibility argument (section 1.6), and nothing published since has overturned it.
## 7. Transfers, escrow and marketplaces

### 7.1 How other systems transfer, and why

| System | Steps | Can it be cancelled? | Delay or lock | Why it is built that way | Source |
|---|---|---|---|---|---|
| ERC-721 token (ENS `.eth` names) | One: the owner, or an "operator" the owner approved earlier, moves the token | No | None | Simplicity; marketplaces rely on standing approvals | https://eips.ethereum.org/EIPS/eip-721 |
| `Ownable2Step` (OpenZeppelin, Nov 2022) | Two: `transferOwnership` names a pending owner; the pending owner calls `acceptOwnership` | Yes: a new start "replaces the pending transfer if there is one" | None; **no expiry** | To stop ownership being lost to a mistyped address. Auditors routinely flag one-step transfer | https://docs.openzeppelin.com/contracts/5.x/api/access |
| `AccessControlDefaultAdminRules` (May 2023) | Two, with a configurable delay between them | Yes, before acceptance | Yes | Adds time to notice a hostile transfer | same page |
| Handshake | Two: `TRANSFER`, about 48 hours, `FINALIZE` | Yes; and `REVOKE` burns the name | 48 hours | Time for the real owner to react to a stolen key | https://hsd-dev.org/protocol/summary.html |
| DNS registrar transfer (ICANN policy in force) | Auth code from the losing registrar; the losing registrar confirms, and silence for five days counts as approval | Yes, within the five days | Registrars may refuse transfers for 60 days after registration or a previous transfer; a 60-day lock after a change of registrant unless the registrant opted out | Domain hijacking. SAC007 (2005) found weak identity checks, consent by an e-mail address visible in Whois, and no urgent way to undo | https://www.icann.org/resources/pages/transfer-policy-2016-06-01-en ; https://www.icann.org/en/ssac/publications/sac-007-domain-name-hijacking-incidents-threats-risks-and-remediation-12-07-2005-en |
| DNS registrar transfer (adopted by the ICANN Board on 7 June 2026, not yet in force) | A transfer code issued only on request, valid 14 days, single use; a notice to the registrant when it is issued and when the transfer completes | Yes, in a five-day window | A uniform 30-day (720-hour) restriction after registration and after a transfer | Same purpose, less friction | https://www.icann.org/en/board-activities-and-meetings/materials/approved-resolutions-regular-meeting-of-the-icann-board-07-06-2026-en |
| **This design** | Two: owner starts, recipient accepts | Yes: owner cancels or recipient declines | Expiry on the offer. **No delay, no lock after a transfer** | | |

Three points for the design.

1. **The two-phase shape with an expiry is ahead of `Ownable2Step` and in line with the new DNS transfer code.** Keep it.
2. **The DNS has an undo, and this design does not.** A registry must reverse a transfer on registrar agreement, a dispute decision or a court order (Transfer Policy above), and there is a dispute procedure with a 12-month limit (https://www.icann.org/resources/pages/tdrp-2016-06-01-en). That is the "ordinary administrative interface" the brief forbids. The price of forbidding it is that every protection has to act *before* finality.
3. **Every mature system that cannot undo puts time in front of finality.** Handshake 48 hours; the DNS 5 days plus a 30- or 60-day lock; exchanges hold withdrawals to a newly added address for 24 to 48 hours (S, https://help.coinbase.com/coinbase/managing-my-account/other/address-book-allowlist). The design has none, so a stolen key takes a name in one block, and the name can then be passed through several holders at once. Locks are not a cure: the thief who took `perl.com` in 2020 waited out the 60 days (https://www.perl.com/article/the-hijacking-of-perl-com/). A delay protects only an owner who is told and who can still act. Section 8.4 proposes an optional owner-set delay with a veto, which is the form that fits a ledger with no administrator.

### 7.2 How people actually lose names and tokens

| Pattern | How it works | Size | Does two-phase transfer stop it? | Source |
|---|---|---|---|---|
| **Address poisoning** | The attacker generates an address whose first and last characters match one the victim uses, and plants it in the victim's history. The victim copies the wrong one | About 270 million attempts on about 17 million victims in two years on two chains; 6,633 successes; at least US$83.8 million (Tsuchiya et al., USENIX Security 2025). One loss of about US$68–71 million on 3 May 2024. On 20 Dec 2025 a victim sent a 50 USDT test, then 49,999,950 USDT 26 minutes later to an address poisoned in between; it matched the first five and last four characters | **No.** The attacker holds the key and accepts | https://www.usenix.org/conference/usenixsecurity25/presentation/tsuchiya ; https://www.theblock.co/post/383423/crypto-trader-loses-50-million-address-poisoning-attack-offers-1-million-bounty-for-return |
| Approval and signature phishing | The victim signs a standing approval or an off-ledger order that the attacker later executes | US$516.8 million in 2022 (Chainalysis); about US$494 million in 2024 and US$83.85 million in 2025 (Scam Sniffer, via press) | Not applicable: **the design has no standing approvals and no off-ledger orders that move a name. Keep it that way** (see 7.4) | https://www.chainalysis.com/blog/approval-phishing-cryptocurrency-scams-2023/ ; https://cointelegraph.com/news/crypto-phishing-losses-fell-83-percent-2025-wallet-drainers |
| "What you see is not what you sign" | Bybit, 21 Feb 2025: over US$1.4 billion taken from a multi-signature wallet. Injected script showed the signers the intended transfer while the hardware wallets were given something else, displayed as unreadable data, which the signers approved blind | One case | **No.** And multi-signature did not help: all signers saw the same false screen | https://www.nccgroup.com/research/in-depth-technical-analysis-of-the-bybit-hack/ |
| Clipboard hijackers | Malware replaces a copied address | About 16,000 detections in 52 countries, Jan 2022 to Feb 2023 (one vendor) | No | https://securelist.com/copy-paste-heist-clipboard-injector-targeting-cryptowallets/109186/ |
| Lookalike names | Zero-width characters, mixed scripts, confusable letters. ENS needed a whole normalisation standard (ENSIP-15, 2023), which admits that some confusables remain | A 2024 study of 4.9 million names in three systems found active typosquatters receiving "thousands of transactions" | No. The design's ASCII-only rule removes most of it; finding D15 covers the rest | https://docs.ens.domains/ensip/15 ; https://arxiv.org/abs/2411.00352 |
| Seller changes the goods before the sale completes | A seller of a wrapped ENS name can, just before the sale executes, set a resolver they control and burn the fuse that would let the buyer change it. Severity is disputed between the reporter and ENS staff | Reported Dec 2024 | **Only if acceptance is bound to the exact state inspected** (finding D8) | https://discuss.ens.domains/t/front-running-vulnerability-in-namewrapper/19938 |
| Wrong destination by plain error | Juno, 4 May 2022: about US$36 million sent to an unusable address because a transaction hash was pasted as the destination; more than 120 validators did not notice | One case | **Yes.** This is exactly what acceptance by the recipient prevents | https://web3isgoinggreat.com/single/juno-accidentally-transfers-36-million-in-seized-funds-to-inaccessible-wallet-address |

So the two-phase transfer earns its place against the last row and does nothing for the first four. The first four are where the money is lost.

### 7.3 Escrow for ordinary domain sales

- Escrow.com's flow: the buyer pays into a trust account; the seller transfers the domain; Escrow.com checks that the public registration data shows the buyer; the money is released (https://www.escrow.com/domains). Fees on that page run from 2.6% (minimum US$50) down to 0.7% above US$10 million.
- It is a licensed business: state money-transmitter or escrow licences in the United States, an Australian financial-services licence, a Canadian registration (https://www.escrow.com/escrow-licenses).
- "Fast transfer" networks work by the seller authorising the registrar in advance, so that the name moves automatically on sale (S, https://www.afternic.com/fast-transfer). That is a standing approval. It is convenient, and it is the pattern phishing exploits (7.2).
- An escrow agent for this ledger can be modelled with what the design already has: the agent's key is one of the keys of a 2-of-2 or 2-of-3 recipient specification, or the seller transfers the name to the agent, who transfers it on. No new mechanism is needed, and the agent, not the project, carries the licensing question.

### 7.4 What "atomic domain and payment settlement" really requires

**The theory.** Exchanging two things fairly between two parties who do not trust each other is impossible without a trusted third party (Pagnia and Gärtner 1999, reducing fair exchange to consensus; S, https://web.stanford.edu/class/cs259/WWW08/slides/05-Contract-Signing%20Protocols.pdf). A ledger *is* such a third party, for assets that live on it. So:

| Way to settle | Atomic? | What it needs | Trust | Fits "no proprietary token"? |
|---|---|---|---|---|
| Payment asset on the same ledger | **Yes**, in the strict sense | A balance of something on the name ledger | The witnesses | Only if the asset is someone else's (a claim on money issued by a third party). Then the ledger becomes a payment system, with everything that brings. The design rejects this; I agree |
| Namecoin's "atomic name trading" | Yes | Name and coin in one transaction: "either both transfers succeed or both transfers are not executed at all" | The chain | No: it works only because the coin is native (https://www.namecoin.org/docs/name-owners/atomic-name-trading/) |
| Hash-time-locked swap with an outside payment system | **No. "Atomic" only if both ledgers stay live and uncensored through the time window, and both parties stay online** | A hash lock and a time lock on both sides | Both ledgers, and clocks | Yes. Problems below |
| Escrow agent | No; it is trusted | Nothing new on the ledger | The agent | Yes |
| The witnesses act as escrow (watch an outside payment, then release the name) | No | Witnesses run an oracle for another ledger | The witnesses, now also for facts outside their ledger | Yes, and it turns volunteer witnesses into a payment intermediary. Not recommended |

**What goes wrong with hash-time-locked swaps.**

1. **The free option.** Whoever moves second can wait, watch the market, and walk away at no cost. Han, Lin and Yu (AFT 2019) show an atomic swap is equivalent to an American call option with no premium (https://eprint.iacr.org/2019/896). For a name, the buyer gets a free option to buy for the length of the window.
2. **Griefing.** A party can start a swap and abandon it, locking the other side until the timeout. Fixes that charge a premium raise the number of transactions from four to six (S, https://arxiv.org/html/2508.04641v1).
3. **Liveness becomes safety.** If this ledger stalls or censors during the window, one party can end up with both the name and the money. On this ledger two of four witnesses can cause that (finding D7), and ledger time itself stops when the chain is quiet. Central-bank experiments reached the same conclusion about cross-ledger delivery-versus-payment: it works without connecting the ledgers but "may entail a certain principal risk if one of the two counterparties does not complete the necessary process steps" (ECB and Bank of Japan, Project Stella phase 2, March 2018, S, https://www.ecb.europa.eu/pub/pdf/other/stella_project_report_march_2018.pdf).
4. **Cancel must be switched off.** Handshake found that a seller who can cancel can take payment and keep the name; trading needed a locking step first (section 1.4). A hash-locked `transfer-start` must be one the owner *cannot* cancel before expiry. That is a different operation from the ordinary cancellable start, with a different risk for the seller (the name is frozen for the whole window).
5. **Real-world use is narrow.** The main live use of hash-time-locks is swaps between Bitcoin and the Lightning network (S, https://api.docs.boltz.exchange/lifecycle.html). One large cross-chain exchange explicitly avoids atomic swaps because they need interactivity and a counterparty (S, https://docs.thorchain.org/thornodes/frequently-asked-questions).

**Verdict on section E of the brief.** "Smart-contract escrow" and "atomic domain and payment settlement" cannot both be delivered, in the strict sense, by a ledger that holds no payment asset. What can be delivered honestly is: listings and offers as signed statements off the ledger; a non-cancellable, hash-locked transfer as an *option* for parties who accept the risks above; and plain two-phase transfer with an escrow agent as the recommended path for a sale that matters. The word "atomic" should not be used for the hash-locked path.

**One thing not to build.** Signed off-ledger listings must never be executable by a third party without a fresh signature from the owner at the time of sale. The zero-price listing thefts on NFT marketplaces (one signed order took 134 tokens at a price of zero in December 2022; S, https://defihacklabs.substack.com/p/user-asset-security-lesson-7-offline) come from exactly that: an old signature that a counterparty can execute later.

### 7.5 What measurably reduces wrong-recipient mistakes

| Measure | Evidence | Source | Use here |
|---|---|---|---|
| Checksum in the written form of a key | EIP-55: a mistyped address passes with probability 0.0247%. Bech32: detects any error in up to 4 characters, misses fewer than 1 in 10⁹ beyond that, and avoids look-alike characters and mixed case | https://eips.ethereum.org/EIPS/eip-55 ; https://github.com/bitcoin/bips/blob/master/bip-0173.mediawiki | **Adopt** a Bech32m-style encoding for owner keys. It stops typing errors. It does nothing against a deliberately similar key |
| How a fingerprint is written | 1,047 participants, six formats: hexadecimal was worst against near-match attacks; words and sentences were best; plain digits beat hexadecimal | Dechand et al., USENIX Security 2016, https://www.usenix.org/conference/usenixsecurity16/technical-sessions/presentation/dechand | **Show key fingerprints as words, not hexadecimal** |
| How long a fingerprint is | Attacks missed by users: 13.2% at 20 digits, 30.9% at 40, 43.5% at 60. Longer strings are compared worse | https://arxiv.org/html/2306.04574v2 | Do not rely on people comparing long strings |
| People compare the ends | The December 2025 loss matched the first five and last four characters; attention falls off along a string | section 7.2 | **Never shorten a key to "abcd…wxyz" on a confirmation screen** |
| Explaining why the check matters | Completion of a verification step rose from 14% to 79% | S, Vaziripour et al., SOUPS 2017, https://www.usenix.org/conference/soups2017/technical-sessions/presentation/vaziripour | One sentence on the screen |
| Name-matching the payee | UK Confirmation of Payee: over 2 million checks a day; a 59% fall in wrong-account claims is quoted by the regulator from a vendor publication, not its own data. Mandatory in the euro area since 9 Oct 2025 | https://www.psr.org.uk/news-and-updates/latest-news/news/fraud-prevention-is-key-during-international-fraud-awareness-week/ | **The strongest idea here.** The equivalent is a local petname: "you are transferring to a key you have saved as *Bob (met 3 March)*" versus "**a key you have never used**" |
| A test transfer first | Did not help in the December 2025 case: the poisoning happened between the test and the real transfer | section 7.2 | Not a defence |
| Delay for a new recipient | Exchanges hold withdrawals to a new address 24–48 hours. I found no published measurement of the effect | S, https://help.coinbase.com/coinbase/managing-my-account/other/address-book-allowlist | Optional, owner-set (section 8.4) |

**The best single measure the design can add is to turn the transfer round.** Today Alice types or pastes Bob's key. Instead: Bob's node creates a signed "request to receive `mycompany.tur`" naming the exact name and his owner specification; Alice's node shows "Bob (your saved contact / an unknown key) asks to receive `mycompany.tur`"; Alice's `transfer-start` carries the hash of that request. Then no key is ever copied by a person, an attacker cannot plant a look-alike in a history, and both signatures name the same name and the same key. This is "pull over push". It costs no new ledger rule, only a client flow and one optional field. Bob's acceptance stays as it is.
## 8. Recovery

### 8.1 What deployed systems do

| System | Who starts recovery | Delay | **Who can cancel** | Who finishes | Source |
|---|---|---|---|---|---|
| Buterin's 2021 description | A majority of at least 3 guardians replaces the signing key | Guardian changes take effect "only after a delay (often 1-3 days)" | n/a. He treats theft separately: a vault with a one-week exit delay during which "the signing key (or, by extension, the guardians) can cancel" | Guardians | https://vitalik.eth.limo/general/2021/01/11/recovery.html |
| **Argent** (Ethereum contracts) | A majority of guardians; the owner's signature is *disallowed* | A security period of 36 or 48 hours (sources differ; not verified from a primary source) | **A majority of (owner + guardians).** With two or more guardians the owner alone cannot cancel | Anyone, after the delay | https://raw.githubusercontent.com/argentlabs/argent-contracts/develop/contracts/modules/ArgentModule.sol |
| Safe{RecoveryHub} (Dec 2023) | A named recoverer | 28 days by default (7, 14, 56 offered) | Current signers, during the delay and after it | Anyone, after the delay | https://help.safe.global/en/articles/110656-account-recovery-with-safe-recoveryhub |
| Candide module for Safe | A threshold of guardians | 3, 7 or 14 days | "If the owner still controls the account, they can call `cancelRecovery` at any point" | Guardians | https://docs.candide.dev/wallet/plugins/recovery-with-guardians/ |
| **did:plc** (Bluesky) | Any rotation key acts at once | None before; **72 hours after** | **Only a higher-ranked key**, by signing an operation that overrides the lower key's | n/a | https://web.plc.directory/spec/v0.1/did-plc |
| Bitcoin vault proposal (BIP-345) | The everyday key triggers a withdrawal | Set by the owner | "At any time prior to final withdrawal, the coins can be spent to the recovery path" by the recovery key | Everyday key, after the delay | https://github.com/bitcoin/bips/blob/master/bip-0345.mediawiki |
| Liana (Bitcoin wallet) | A recovery key becomes usable after coins sit unmoved for a set time | Months, typically | The owner, by moving the coins ("refreshing") before the time runs out | Recovery key | S, https://github.com/wizardsardine/liana |
| Casa inheritance | The heir's request | 6 months, with monthly notices | The owner, at any time | The service | S, https://support.casa.io/knowledge/what-is-the-request-access-process-for-inheritance |
| **This design** | Recovery keys (threshold) | Set by the owner, at least the ledger minimum | **The owner key alone** | Recovery keys | |

The design's rule (owner alone cancels) matches Safe and Candide. It is the opposite of Argent and did:plc. The two camps protect against different things:

- **Owner-alone cancel** protects the owner from bad recovery keys. It gives nothing when the owner key is stolen, because the thief cancels.
- **Higher key wins (did:plc, vaults)** protects against theft of the everyday key. It makes the recovery keys the real owners: whoever holds them can take the name and nobody can stop them.
- **Argent's majority-of-everyone** sits between: neither a lone thief of the owner key nor a minority of guardians can decide alone.

### 8.2 Is the design's reasoning right?

The design says: recovery by delay protects against loss of the owner key, not theft; against theft the protection is multi-signature ownership; a pending recovery blocks transfer acceptance so that a thief cannot race the recovery. Each part:

| Claim in the design | Verdict | Why |
|---|---|---|
| "Protects against LOSS … not theft" | **Correct, and understated** | A thief does not need to cancel anything. `set-recovery` is an ordinary owner operation with no delay, so the thief's first act is to remove the recovery keys or replace them with their own. Recovery never starts |
| "A pending recovery blocks transfer acceptance; this stops a thief from racing the recovery" | **Correct but nearly empty** | It only helps if the recovery was started before the thief acted, and even then the thief cancels the recovery and transfers. The block does create a new problem: anyone holding recovery keys can obstruct every sale by starting a recovery whenever a transfer is pending. With the shared version counter (finding D10) each start and each cancel also invalidates the buyer's signed acceptance |
| "Against theft the protection is multi-signature ownership" | **Partly** | True for theft of one key. Section 8.5 records what multi-signature did not survive: keys that were not independent, and a shared false screen |
| Implicit: adding recovery is safe | **No** | Recovery keys are a second way to take the name. If they are stolen, the thief starts a recovery and wins unless the owner notices within the delay and still has the owner key. A name with recovery is as safe as the weaker of the two key sets, discounted by how closely the owner watches |
| "Visible to every follower (that is the notification)" | **Not a notification** | Something has to be online, watching that one record, and able to reach the owner. Every source says the same: "The value of vaults is contingent upon having monitoring in place" (BIP-345); Candide's documentation warns that the grace period protects only an owner who learns of the recovery; the Ronin bridge theft of March 2022 went unnoticed for six days (S, https://techcrunch.com/2022/03/29/axie-infinitys-ronin-network-suffers-%e2%89%88625m-exploit-in-largest-defi-hack-to-date) |

There is a limit no arrangement escapes: **if an attacker holds exactly what the rightful owner holds, the ledger cannot tell them apart.** Every working scheme gives the rightful owner something the attacker lacks: a colder key, more people, or time and attention. I found this stated in designs, not as a theorem.

### 8.3 Griefing and watching

- **Repeated starts.** Recovery keys can start a recovery again each time the owner cancels. Each round costs the owner a signature and, as designed, freezes sales. Limit it: after a cancelled recovery, a new start is refused for a cooling period.
- **Repeated cancels.** A thief with the owner key cancels for ever. Under the arrangement in 8.4 the thief cannot.
- **Replay of a recovery.** BIP-345 notes that an unauthorised recovery "can be replayed by any observer". The design's epoch and version fields prevent the equivalent.
- **Who watches.** Lightning's "watchtowers" exist because that protocol assumes someone is online to answer within a window (S, https://github.com/lightningnetwork/lnd/blob/master/docs/watchtower.md). Here the job is lighter, because a watcher needs no secret: any follower can watch any name and raise an alarm. The project should ship this as a function of every node ("watch these names; alert me by these means"), let the owner name other people's nodes as extra watchers, and say plainly that a recovery delay shorter than the owner's longest likely absence is not protection.
- **Do people set recovery up at all?** I found no published figure for social-recovery wallets. The nearest proxy: on Bluesky's servers 157 users (0.0034%) hold their own rotation key; on third-party servers 2.38% (undated independent analysis, S, https://rob.leaflet.pub/3m7isflo7ls23). Expect almost nobody to configure recovery unless the client does it for them at registration.

### 8.4 The best-known arrangement, adapted to this design

The proposal combines three deployed ideas: Argent's cancel rule, did:plc's ranked override window, and the vault's delay on the dangerous operations. It is my synthesis; each element is in production somewhere, the combination is not.

**Three kinds of operation.**

| Kind | Operations | Rule |
|---|---|---|
| Everyday | `set-target`, administrators, delegated sub-names | Owner threshold; immediate. As now |
| **Ownership-changing** | `transfer-start`, `set-recovery`, `subname-release`, creating an independent sub-name, rotating owner keys | Owner threshold. **If the name has recovery keys, these take effect only after a delay the owner chose earlier (the "guard delay"), unless co-signed by the recovery threshold, in which case they are immediate.** During the delay the recovery threshold can veto. A name with no recovery keys behaves exactly as today |
| Recovery | `recovery-start`, `recovery-finish` | Recovery threshold; delay as now |

**Who can cancel what.**

| Pending thing | Who can cancel | Reason |
|---|---|---|
| Owner's delayed ownership-changing operation | The owner (changed their mind), **or the recovery threshold** (veto) | A thief with only the owner key can no longer remove the recovery keys or move the name at once. The rightful owner, or the guardians, see it and veto |
| Recovery started by the recovery keys | **Owner threshold plus at least one recovery key** (Argent's rule), *or* the owner alone if the owner set that option when configuring recovery | A thief with only the owner key cannot cancel a recovery for ever. A single dishonest recovery-key holder cannot take the name while the owner and one honest holder are alive |

**What each attacker can now do.**

| Attacker holds | Today's design | Proposed |
|---|---|---|
| Owner key only | Takes the name in one block, for good | Can change the target and administrators at once (nuisance, visible). Any attempt to move the name or touch recovery waits out the guard delay and is vetoed. The recovery keys then recover the name to a new owner key |
| Recovery threshold only | Takes the name unless the owner notices within the delay and cancels alone | Takes the name unless the owner notices and cancels with the help of one recovery-key holder who is not part of the attack. **If every holder colludes, the owner loses the name; today the owner alone could cancel.** That is the price of denying a thief the cancel. It is why the owner-alone option stays available, and why the recovery threshold should be lower than the number of holders |
| Owner key and fewer than the recovery threshold | Takes the name | Takes it only if the others fail to veto within the guard delay |
| Owner key and the recovery threshold | Takes the name | Takes the name. Nothing helps; see the limit in 8.2 |
| Nothing, but the owner lost the owner key | Recovery works | Recovery works; nobody can cancel it except by the rule above |

**Costs, stated honestly.**

- It is more to implement and explain: one more per-name setting (the guard delay), one more pending slot, and a second cancel rule.
- A sale by an owner who has recovery keys is either slow (guard delay) or needs the recovery keys to co-sign. That is the point, and it is also friction.
- The veto is a new griefing tool for recovery-key holders: they can block the owner's sales. The owner chose them, and the owner can replace them, but replacing them is itself an ownership-changing operation they can veto. That circle is real. The exit is the same as Argent's: a very long "override" delay (say 90 days) after which the owner's change of recovery keys takes effect even against a veto, and after which a recovery takes effect even against cancels. Whoever is still acting after 90 days of public notice wins. This favours whoever is patient and watching, which is usually the rightful party.
- It still needs a watcher (8.3).

**If only one thing is changed** before the prototype freezes its record format: make `set-recovery` and `transfer-start` subject to an optional per-name delay with a recovery-key veto, and make owner-alone cancellation of a recovery an option the owner sets rather than the rule. The record needs the fields now; the client can default them to "off".

### 8.5 Multi-signature practice

| Case | Set-up and failure | Lesson | Source |
|---|---|---|---|
| Ronin, 23 Mar 2022 | 5 of 9; four keys held by one company and a fifth reachable through a permission that was never withdrawn; about US$625 million | **The keys were not independent** | S, techcrunch link in 8.2 |
| Harmony, 24 Jun 2022 | 2 of 5; two keys stolen; about US$100 million | Threshold too low | S, https://halborn.com/explained-the-harmony-horizon-bridge-hack |
| Multichain, July 2023 | "Multi-party" keys all under one person's control | A threshold scheme can hide a single custodian | S, https://blockworks.co/news/multichain-founder-family-arrested |
| Parity, 2017 | A shared code library was destroyed, freezing about 513,774 ETH | One shared dependency defeats any threshold | S, https://medium.com/paritytech/a-postmortem-on-the-parity-multi-sig-library-self-destruct-63daca3a4cf7 |
| Bybit, Feb 2025 | Three signers, one false screen | **The interface is part of what is trusted** | section 7.2 |

- The design's on-ledger key list with a threshold (up to 8 keys) is the right shape: the ledger shows who signed, and keys can be rotated visibly. Threshold signatures (FROST, RFC 9591, June 2024, https://www.rfc-editor.org/rfc/rfc9591.html) produce one ordinary-looking signature, which is smaller and private, but the ledger "cannot see who signed", key generation is "out of scope" of the RFC, and it "does not provide robustness". Use the key list on the ledger; let an owner use FROST privately behind one key if they wish.
- The design lacks an operation to change the owner's keys without a transfer (finding D13). Multi-signature owners need it more than anyone: people leave, keys are replaced.
- What I did not research: which thresholds people actually use.

### 8.6 Hardware keys and passkeys

| Fact | Consequence for the ledger | Source |
|---|---|---|
| A WebAuthn (passkey, FIDO2) signature is over `authenticatorData` and a SHA-256 hash of `clientDataJSON`, which contains a challenge and the web origin. It is not a signature over the message | The ledger cannot verify a passkey signature as an ordinary signature over an operation. The verifier must rebuild that structure and check that the challenge equals the operation's hash. This is a new signature type, with JSON parsing inside consensus-critical code | https://developer.mozilla.org/en-US/docs/Web/API/AuthenticatorAssertionResponse/signature |
| Passkeys are almost always P-256 (ECDSA), not Ed25519 | A second curve in the verifier. Ethereum added a P-256 precompile in the Fusaka upgrade on 3 Dec 2025 (EIP-7951, which "supersedes RIP-7212… without the vulnerability"). Solana has one since June 2025. Sui, Aptos, Stellar and Tempo accept passkey signatures natively | https://eips.ethereum.org/EIPS/eip-7951 ; https://blog.ethereum.org/2025/11/06/fusaka-mainnet-announcement ; https://docs.sui.io/concepts/cryptography/passkeys |
| A passkey is bound to a "relying party" identifier, which is a DNS domain | A name on this ledger would be owned by a credential tied to some web domain. If that domain is lost, the passkey may no longer be usable from a browser. This is a dependency on the DNS at the root of ownership | https://www.w3.org/TR/webauthn-3/ |
| Synced passkeys live in Apple's or Google's cloud; device-bound ones cannot be backed up | Sui's documentation advises against a single passkey as sole custody for high-value accounts. A passkey is a good second signer in a threshold and a poor sole owner | https://docs.sui.io/concepts/cryptography/passkeys |
| Some FIDO2 hardware keys can sign with Ed25519 (YubiKey firmware 5.2.3 and later, as used by OpenSSH's `ed25519-sk`), but still in the WebAuthn format | No shortcut: the format problem remains | S, https://wiki.gentoo.org/wiki/YubiKey/SSH |
| Hardware wallets showing unreadable data led directly to the Bybit loss; the industry response is "clear signing" (ERC-7730, still a draft) | Operations should be small, fixed-format and displayable in full on a small screen. The design's JSON payload with a name, a recipient and a deadline is close to that. Keep operations human-readable | S, https://eips.ethereum.org/EIPS/eip-7730 |

Recommendation: the design is right to leave hardware-key signatures as "designed only". Do two cheap things now: put a scheme tag on every key in an owner specification (also needed for finding D20), and keep every operation short enough to read in full on a hardware device. Add the WebAuthn verifier later, as a second signer type, never as the only key of a name.

### 8.7 Inheritance

- Deployed inheritance is a long-delay recovery with the owner's silence as the trigger: Google's Inactive Account Manager notifies up to 10 contacts after a period of inactivity (https://support.google.com/accounts/answer/3036546?hl=en); Casa uses a six-month request period; Liana uses coins left unmoved. Apple's Legacy Contact needs "both the access key and your death certificate" and excludes passwords and passkeys (https://support.apple.com/en-us/102631). Ordinary registrars ask for a death certificate and proof of authority over the estate (S, https://www.godaddy.com/en/help/how-to-gain-access-to-domains-or-accounts-after-account-holders-death-8356).
- The design's time-delayed recovery with a long delay (months) already is an inheritance mechanism. Nothing more is needed in the protocol. What is needed is for the client to offer it in those words, and for the owner to know that the heir holds a key that can take the name if the owner stops watching.
- Because names never expire (finding D4), a name whose owner dies with no recovery keys is gone for good. In the DNS it would lapse and return to the pool.
## 9. Security checklist for this design

"Handled" below means handled by the first version of the design, as written. I have not read the implementation. Finding numbers (D1 to D21) are used again in the verdict table.

### 9.1 The brief's own list (section G)

| Threat | Handled? | What the design does | The specific gap |
|---|---|---|---|
| Incorrect recipient address | **Partly** | Two-phase transfer: a transfer to a key nobody holds is never accepted and expires. Bob's node shows the name and Alice's fingerprint | Two-phase stops typing errors. It does not stop deception: an attacker who gets Alice to paste the attacker's key will accept gladly. That is the address-poisoning pattern (section 7.2). The design fixes neither the fingerprint format nor its length, and a short fingerprint can be matched by brute force. Alice's screen is not specified at all. See 7.5 for what measurably helps |
| Unauthorized transfer | **Yes, for the protocol** | Only the owner threshold can start; only the recipient threshold can accept; both signatures are checked by every follower | None in the rules. The exposure is the key (next row) and the signing screen: what the person sees must be what is signed (section 7.2, the 2025 Bybit case) |
| Compromised private key | **Weak** | Multi-signature owners. The design says plainly that delayed recovery does not protect against theft | A thief with a single owner key can, in one block: remove or replace the recovery keys (`set-recovery` has no delay), start a transfer to a key of their own and accept it. Nothing slows this down and nothing can undo it. There is no owner-key rotation operation other than a transfer, and a transfer clears recovery and administrators (D13). Section 8 proposes the repair (D3) |
| Replay | **Yes, with one hole** | Every operation names the ledger, the name, the ownership epoch and the record version. A replayed operation finds the version moved on | **D14.** If a delegated sub-name is removed and later created again, do its epoch and version counters restart? If they do, old operations for that sub-name signed by the parent's owner (for example an old `subname-remove`) become valid again and anyone holding a copy can replay them. The design does not say. Counters must survive removal (keep a tombstone), or operations must name the id of the operation that created the record |
| Signature reuse | **Mostly** | The signed container carries a `kind`, and the payload carries the ledger id | (1) The same Ed25519 key must not be usable as owner key, site key and witness key with payloads that could be confused; the `kind` field must be covered by the signature and must differ for each use. (2) **D11**: ids are computed over signature bytes (section 3.5 c) |
| Conflicting transfer requests | **Yes** | One pending transfer per name; the ledger's order decides between "accept" and "cancel"; the loser is invalid | **D10.** The version counter is shared by everyone who may act on a record. Any applied operation by one party invalidates the in-flight operations of all others. A recovery-key holder can start and re-start a recovery to bump the version each time Bob signs an acceptance. An administrator, if allowed to act during a pending transfer, can do the same with `set-target`. `transfer-accept` already names the transfer id, and the record is frozen while a transfer is pending; binding acceptance to the transfer id and the ownership epoch is enough. The version check should apply to the owner's own operations only |
| Malicious delegated administrators | **No** | Administrators have named permissions and an end date, and are cleared on transfer | **D9.** `subname-create` may be signed by "an admin with `subnames`", and the mode may be `independent { owner }`. An independent sub-name can never be changed or removed by the parent. So an administrator can hand `www`, `mail` or `login` under the name to a key of their own, permanently, and removing the administrator afterwards does not undo it. Administrators must be limited to delegated sub-names; creating or releasing an independent sub-name must need the owner threshold. Also unspecified: whether administrators can act while a transfer is pending (they should not) |
| Sub-domain ownership attacks | **Partly** | Independent sub-names are separate records that survive a parent transfer, as the brief requires | **D8.** Between the moment Bob inspects the name and the moment he accepts, the seller can still act on the sub-tree unless the freeze covers it: `subname-release` and `subname-create independent` both give away parts of the name for ever. The design freezes "the name" for "the owner"; it must say that every parent-side operation on the sub-tree, by owner, administrator or manager, is refused while a transfer is pending. And even without a race, a buyer inherits every independent sub-name the seller ever created. The acceptance screen must list them. ENS bounds this problem with expiry: an emancipated sub-name cannot outlive its parent's registration (section 1.2). This design has no expiry, so the grant is perpetual |

The brief also says "domain ownership cannot become ambiguous during a transfer". The design meets this: ownership changes in one operation, in one final block. The brief's "a completed transfer must not be reversible through an ordinary administrative interface" is met too: there is no such interface. But note what the absence means in practice. Ordinary domain registries must undo a transfer on a dispute decision or a court order (section 7.1). This ledger cannot, by design. A stolen name stays stolen.

### 9.2 What the literature adds

| Threat | Handled? | Gap and repair |
|---|---|---|
| **Front-running of first registration** by a witness, the leader or anyone on the gossip path | **No (D1)** | See 9.3 |
| Censorship by a leader | Yes for one leader | Leaders rotate by hash, so one faulty leader delays an operation by its own epochs only, provided operations are gossiped to all witnesses and clients submit to more than one witness (section 3.5 a) |
| Censorship by a coalition | **Misstated (D7)** | More than one third of the witnesses (2 of 4) can censor a chosen operation indefinitely by withholding votes, with no evidence left behind. The documents say two thirds |
| Long-range fork with old keys | Not applicable yet; **open once the witness set can change (D17)** | With a fixed set there are no "old" keys: stealing `q` current keys is simply a failure of the trust assumption. As soon as witnesses can be replaced, the keys of retired witnesses can sign a second history from the point where they were still members. A new follower syncing from genesis cannot tell the two apart. Known repairs: followers keep their latest final block and refuse a conflicting one; new followers start from a recent checkpoint obtained from several sources; retired witnesses delete keys (unverifiable) or use forward-secure signatures; checkpoints are published somewhere the old keys cannot rewrite (section 4.5). Today's version of the same problem: **where does a new follower get the genesis document?** Whoever can substitute it controls the follower's whole view. The design does not say |
| Eclipse of a follower | **No (D6)** | Cannot forge, can withhold. See 3.6 for the signed-freshness repair |
| State bloat and spam | **No (D4)** | No fee, no expiry, a per-key limit that many keys defeat. One script can register every English word under an open suffix in a day, and the records stay for ever. Each record also carries its whole history inside the state (D19): the history is already in the blocks, so the record should keep at most a running hash of it. The only real limiter left is each witness's connection rate limit, which is discretion by another name (section 6) |
| Homographs and confusable names, even in ASCII | **Partly (D15)** | Excluding Unicode is right. But the grammar ("letters, digits and `-`, not starting or ending with `-`") admits labels that begin `xn--`. Those are ASCII, and browsers and many libraries display them as the Unicode they encode, so homographs come back through the side door. RFC 5890 reserves every label with `--` in positions 3 and 4 ("R-LDH labels", https://www.rfc-editor.org/rfc/rfc5890.txt); the engine should refuse them all. ASCII alone still confuses: `rn`/`m`, `l`/`1`, `0`/`o`, `vv`/`w`, and added or removed hyphens. Typo and "combosquatting" abuse of plain ASCII names is large in the DNS (Kintis et al., CCS 2017, https://arxiv.org/abs/1708.08519: more than 468 billion DNS records analysed over almost six years). No rule removes this; a registration-time warning for names within one confusable edit of an existing name is cheap |
| Expired-transfer edge cases | **Under-specified** | (1) Is acceptance in the block whose time equals `expires_at` valid? Pick one and test it. (2) "Removed by the next operation or lazily on read" must not change the version, or the owner cannot pre-sign the next operation. (3) A far-future expiry is a way to freeze a name; harmless for the owner, who can cancel, but a thief can use it to stall. (4) A Byzantine leader can push an acceptance past the deadline (section 3.5 b). Refuse expiries closer than a set minimum |
| Cross-ledger replay | Yes | The ledger id is in every operation. The ledger id must be derived from the whole genesis document, so that a test ledger and a real one can never share it |
| Previous owner still controls the content | **No (D16)** | After a transfer the name keeps pointing at the old site id, because the brief asks that the content stay available. The old site key still belongs to Alice. Until Bob changes the target, Alice can publish anything under Bob's name. Repair: at acceptance, freeze the kept target to the exact published version (a content hash), not to the changeable site id, and show Bob a warning until he sets his own target |
| Witness set too small to maintain | **Design limit (D17)** | n = 4 tolerates one fault. One witness down for an upgrade plus one slow witness stops the ledger. A lost witness key cannot be replaced at all, because the set is fixed. For anything beyond a demonstration: n ≥ 7, and a membership-change procedure before launch, not after |
| Hash-locked swap option | Designed only (D18) | Section 7.4: a swap's safety would depend on this ledger staying live and uncensored through the time window. Two witnesses can break that |
| Permanent public history | Not addressed (D19) | Owner keys, every transfer and every past target are public for ever and cannot be erased. That is the brief's "permanent transfer history". It is also personal data where an owner is a person (section 5.8) |
| Quantum computers | Not addressed (D20) | Names are meant to last. Every owner's Ed25519 public key sits on the ledger for good. The record format should carry a signature-scheme tag now, so that a later version can add a post-quantum scheme (NIST FIPS 204, the lattice-based signature standard, was published on 13 August 2024, https://csrc.nist.gov/pubs/fips/204/final) and owners can rotate to it. This costs one byte today and a hard migration later if left out |

Two implementation notes that are not design flaws but are easy to get wrong (D21): a leader must persist "I proposed in epoch e" before sending, exactly as for votes, or a restart makes an honest leader equivocate; and the pending set must follow the rule in section 3.5 a.

### 9.3 Front-running of first registrations: should commit–reveal be in the prototype? Yes.

**The attack.** A `register` operation carries the name in clear text. Before it is in a final block it is seen by the witness that received it, by every witness it is echoed to, and by the leader that will order it. Any of them can create a key, sign a registration of the same name, and place it first. The leader of the epoch does not even need luck: it chooses the order inside its own block. First valid registration in ledger order wins, so the honest applicant loses the name and learns only that "the name is taken". The per-key limit of five a day does not hinder this.

**Why it matters more here than on a public chain.** On a public chain the front-runner is an anonymous stranger in a large crowd. Here the people who see every registration first are a small, fixed, named group, and they are the same people the system asks everyone to trust. The first time a witness operator, or someone with access to a witness machine, is suspected of taking a good name, the registry's reputation is gone, and there will be no evidence either way.

**What prior systems do.** Every first-come registry that I examined hides the name until the order is fixed:

| System | Mechanism | Source |
|---|---|---|
| Namecoin (2011) | `name_new` publishes only a salted hash; `name_firstupdate` reveals the name at least 12 blocks later | https://www.namecoin.org/docs/faq/ |
| ENS (2019 registrar controller) | `commit` a hash of the name, the owner and a secret; wait at least 60 seconds and at most 24 hours; then `register`. Purpose: to "prevent a malicious actor from seeing your `register` transaction in the public mempool" | https://docs.ens.domains/registry/eth |
| Blockstack / Stacks BNS | Preorder (hash), then register. When version 2 added a one-step "fast-claim", its own documentation labelled it "susceptible to front-running" | https://files.usenix.org/s3fs-public/cdn/atc16_paper-ali.pdf ; https://github.com/Trust-Machines/BNS-V2 |
| Handshake | A different route to the same end: the name is public but the bids are sealed | https://hsd-dev.org/protocol/summary.html |

The known limit: commit–reveal does not stop whoever controls ordering outright. Namecoin's FAQ admits a majority miner could steal a name at the reveal step (same URL). Here "controls ordering outright" means two thirds of the witnesses.

**What it costs here.** Two operations instead of one:

1. `register-commit { commitment }`, where the commitment is a hash of the ledger id, the name, the owner specification and a random salt. It is signed by any key and reveals nothing.
2. `register { name, owner, target, salt }`, valid only if a matching commitment is in a final block that is at least a minimum age old (some tens of epochs) and at most a maximum age old (a day). Commitments older than the maximum are deleted from state.

A front-runner who sees step 2 has no commitment of the required age and cannot win. To beat it, a coalition must censor the reveal for the whole minimum age while its own commitment matures; one leader cannot, a blocking coalition can, and that is the censorship threshold of finding D7, not a new weakness.

**Why now and not later.** It changes the operation set, the state (a commitment table with expiry) and the rate-limit rule (limit commitments, since they are what an attacker can spam). Adding it after there are followers in the field is a ledger-format change. Adding it now is a small one. The brief's demonstration starts with "Alice owns mycompany.ai", so registration is on the demonstrated path.

**What it does not fix.** Commit–reveal hides *which* name is being registered. It does nothing about someone registering ten thousand good names for themselves before any real user arrives (section 6). It also does not help once names can be claimed by proof of DNS control, where the order of arrival no longer decides.
## 10. Verdict

### 10.1 Design element by design element

"Source" points to the section of this report that holds the evidence and URLs.

| # | Design element | Verdict | Reason | Source |
|---|---|---|---|---|
| 1 | A ledger with one agreed order, for names only | **KEEP** | Contested first registration, accept-versus-cancel and deadlines are real consensus problems. A total order is more than the minimum (per-name agreement would do) but is the simplest correct way, and the system that ran a consensus-free path beside consensus removed it in 2026 | 2.2, 2.3 |
| 2 | Streamlet, own implementation, published rules unchanged | **KEEP** for the prototype, behind a narrow replaceable interface | Faithful to the paper; a machine-checked safety proof of the published rules exists; performance does not matter here. But nobody else runs it and there is no maintained Rust implementation to share bugs with. Simplex is the successor to move to if behaviour under faulty leaders becomes a problem | 3.1–3.4 |
| 3 | "Propose only if there is a pending operation or a non-final block" | **CHANGE** (D5) | Safe, but never goes quiet as written: the tip block is never final, so the condition is always true after the first operation. Use "a non-final block that contains operations" | 3.5 a |
| 4 | Echo of proposals and votes | **ADD** echo of operations; state when an operation leaves the pending set (D21) | The paper echoes transactions as well. Without it one witness can drop an operation and liveness under the silence rule is not guaranteed | 3.1, 3.5 a |
| 5 | Ledger time = epoch number × epoch length | **KEEP**, and **CHANGE** the definition (D12) | A minority cannot skew it (better than Tendermint's block time). But the text must say an operation is judged at its own block's epoch, followers should reject blocks far ahead of their clock, and witnesses need authenticated time | 3.5 b |
| 6 | Followers accept finality only from certificates they check | **KEEP**; **ADD** signed freshness statements (D6) | Certificates prove "final", not "latest". Once the chain may go quiet, a cut-off follower reports a stale owner with no warning | 3.6 |
| 7 | The stated limits ("two-thirds collusion can censor") | **CHANGE** (D7) | More than one third (2 of 4) can halt or selectively censor, leaving no evidence | 3.6, 4.2 |
| 8 | Fixed set of 4 witnesses in genesis | **KEEP** for the demonstration; **ADD** a membership-change design, n ≥ 7, a genesis and checkpoint distribution plan (D17) | A fixed set cannot replace a lost key. Membership change is where permissioned chains halt in practice. Old keys become an attack once the set changes | 4.4, 4.5 |
| 9 | Ids computed over kind, payload, signer and signature | **CHANGE** (D11) | Ids should cover the payload only; fix one Ed25519 verification rule in the specification | 3.5 c |
| 10 | Names: lower-case ASCII letters, digits, hyphen | **KEEP**; **ADD** refusal of labels with `--` in positions 3–4, and a confusable-name warning (D15) | `xn--` labels are ASCII and display as Unicode | 9.2 |
| 11 | Open suffix `ai` | **CHANGE** (D2) | A delegated country-code domain worth about half of Anguilla's government revenue. Unaware software resolves the same text to the real site. No precedent found for copying a delegated suffix | 5.1, 5.6, 5.7 |
| 12 | Open suffix `tur` | **CHANGE or decide knowingly** (D2) | The ISO alpha-3 code of Türkiye; cannot be delegated in the DNS under current rules, and cannot be made official either. `tur.alt` (RFC 9476) cannot collide | 5.3, 5.4 |
| 13 | First valid registration in ledger order wins | **ADD** commit–reveal, in the prototype (D1) | Every witness sees every name before it is final; every comparable prior system hides it; retrofitting changes the ledger format | 9.3 |
| 14 | Limit of 5 registrations per key per day | **CHANGE** (D4) | Does not bind. Count per sponsoring witness and call witnesses what they are: registrars with admission policies | 6.2, 6.3 |
| 15 | Names never expire | **ADD** expiry with free renewal and a non-resolving grace period (D4) | Without it the namespace fills for ever with squatted, lost and abandoned names, and state grows without bound. Cannot be added later to names issued as permanent | 6.1, 6.3 |
| 16 | Every operation names ledger, name, ownership epoch, version, validity limit | **KEEP**; **CHANGE** the scope of the version check (D10) | Sound replay protection. But one shared counter lets any party invalidate the others' signed operations | 9.1 |
| 17 | Two-phase transfer with expiry, cancel and decline | **KEEP** | Ahead of the common two-step pattern (which has no expiry); in line with the new DNS transfer code. Stops plain wrong-destination errors | 7.1, 7.2 |
| 18 | "While a transfer is pending the owner can do nothing else" | **CHANGE** (D8) | Extend to administrators, managers and every parent-side sub-name operation; bind acceptance to a digest of what was inspected | 9.1 |
| 19 | Sender types or pastes the recipient's key; "fingerprint visible" | **ADD** a recipient-signed receive request, a checksummed key encoding, word fingerprints, never-shortened keys, a "known / unknown key" line | Two-phase does nothing against look-alike keys, where the measured losses are | 7.2, 7.5 |
| 20 | Transfer increments the epoch and clears administrators and managers | **KEEP** | Avoids the ENS trap of a second role that survives the sale | 1.2 |
| 21 | Target kept by default after transfer | **CHANGE** (D16) | The previous owner still holds the site key and controls what the name shows. Pin the kept target to a content version and warn | 9.2 |
| 22 | Transfers are immediate once accepted; no lock afterwards | **ADD** an optional owner-set guard delay with veto | Every system that cannot undo puts time before finality | 7.1, 8.4 |
| 23 | Multi-signature owner (1–8 keys, threshold) on the ledger | **KEEP**; **ADD** an owner-key rotation operation (D13) and a signature-scheme tag per key (D20) | Right shape: visible signers, visible rotation. Rotation by transfer has side effects | 8.5, 9.2 |
| 24 | Recovery: recovery keys start, delay, owner key alone cancels | **CHANGE** (D3) | A thief with the owner key removes recovery at once; recovery keys add a second way to take the name. Guard `set-recovery` with the delay and veto; make owner-alone cancel an option; add a cooling period; ship a watcher | 8.2–8.4 |
| 25 | A pending recovery blocks transfer acceptance | **CHANGE** | Little protection; a lever for recovery-key holders to block sales. Subsumed by row 24 | 8.2 |
| 26 | Administrator with `subnames` may create sub-names | **CHANGE** (D9) | Must not be able to create independent (irrevocable) sub-names | 9.1 |
| 27 | Delegated and independent sub-names; `subname-release` irreversible | **KEEP**; **ADD** listing at acceptance; counters that survive removal (D14) | Meets the brief. Perpetual independent children are a burden on later buyers; ENS bounds them by expiry | 1.2, 9.1 |
| 28 | Full history inside each record | **CHANGE** (D19) | The blocks already hold it. Keep a running hash | 9.2 |
| 29 | Marketplace: off-ledger listings, hash-locked swap as an option, human escrow | **KEEP** as design only; **CHANGE** the words | Not "atomic". A hash-locked start must be non-cancellable. Listings must never be executable without a fresh owner signature | 7.3, 7.4 |
| 30 | Claims of real DNS names by DNS proof (designed) | **ADD** periodic re-check and lapse | One-time proofs rot: 24% of ENS's are stale | 1.2, 6.2 |
| 31 | Hardware-key (WebAuthn) signatures later | **KEEP** the deferral | A passkey signs a structure, not the operation; it is tied to a DNS domain; poor as a sole key | 8.6 |
| 32 | No slashing; equivocation evidence kept and reported | **KEEP** | Correct for a tokenless set. Note that withholding leaves no evidence | 3.6 |
| 33 | Private data never moves with a name; `note_hash` | **KEEP** | Meets the brief; nothing to add | |
| 34 | Permanent public history of owner keys | **ADD** a plain statement and a legal review (D19) | The July 2026 EDPB guidelines treat keys of natural persons as personal data and say erasure must be designed in | 5.8 |
| 35 | Every follower holds and verifies the whole ledger | **KEEP**, and **say so** | The design's real strength: users can verify everything and can carry the registry on if the operators fail. Sovrin's users could not | 1.11, 2.1 |

### 10.2 The three most serious problems

**1. The demonstration registers a look-alike of a real domain (`mycompany.ai`), and the design leaves the suffix open to all comers.**
Software that does not know the ledger resolves the same text to someone else's site, with their certificates and cookies. The suffix belongs to a government that earns about half its revenue from it. ICANN's committees wrote in September 2026 that unpaired alternative names create "consumer confusion, exploitation, and abuse". A browser friendly to alternative names refuses two-letter suffixes outright. No rule in the ledger can repair this; only the choice of suffix can. The brief names `mycompany.ai`, so this is the owner's decision. The options are: a suffix under `.alt`; or `.ai` names obtainable only by a re-checked proof of control of the real domain; or the demonstration as written, on a test ledger, with the problem stated on the first screen. A real genesis document should never list a delegated suffix as open.

**2. Names are free, perpetual and registered in the clear.**
Three consequences, all with precedent. (a) Scripts will take every good name; the closest precedent ended with 28 real sites among 196,023 names. (b) Nothing ever returns to the pool, because there is no expiry; the one seller that tried "no renewal" now calls the product a craze. (c) The four parties everyone is asked to trust see each registration before it is final and can take the name first, with no evidence either way. Commit–reveal and expiry are small now and impossible later. Fees are a policy choice the brief does not actually forbid for registration.

**3. A stolen owner key takes a name at once and for ever, and the recovery design does not help.**
One block is enough to remove the recovery keys, transfer and accept. There is no delay, no lock and no undo, by the brief's own requirement. Recovery as designed protects only against loss, and adds a second set of keys that can take the name from an owner who is not watching. The DNS, Handshake, Argent, did:plc and every vault design put time and a second authority in front of irreversible change. The record format should carry the fields for that now (section 8.4), even if the client leaves them off by default.

Next in line, and cheap to fix: the silence rule that never goes quiet (D5); the missing freshness signal (D6); the misstated censorship threshold (D7); the administrator who can give sub-names away for ever (D9).

### 10.3 What is genuinely unsolved in the field

| Problem | State |
|---|---|
| Global, memorable names that ordinary users can still get | No mechanism is free, open and squat-resistant. Fees ration; authorities ration; everything else is taken by scripts. The 2013 impossibility argument stands |
| Open membership of the operator set without a token | Sybil problem. Personhood schemes are being banned or retired; trust graphs collapse onto a few operators |
| Fair exchange across two ledgers | Impossible without a trusted party or timing assumptions. Hash-locked swaps give the second mover a free option and turn a stalled ledger into a loss |
| Telling the owner from a thief who holds the same key | Not possible. Every scheme adds a second secret, more people, or time and attention. None is usable enough that people set it up: the nearest measurement is 0.0034% |
| Getting people to check a recipient | Longer fingerprints are compared worse, not better. Matching against a known name works in banking; the equivalent here is a petname |
| Long-range security for a tokenless chain whose set changes | No analysis found. Proof-of-stake remedies rely on punishment; here there is nothing to punish with |
| Coexistence with the DNS | Collisions and leaks are called "inevitable" by ICANN's own security committee. `.alt` avoids collision and gives up browser support |
| Whether trademark and cybersquatting law reaches such names, and what node operators are liable for | No court ruling on the first. Unsettled, and unfavourable in three US partnership cases, on the second |
| Append-only ledgers and the right to erasure | The 2026 European guidance says to design erasure in or keep personal data off the chain |
| Machine-checked liveness of Streamlet or Simplex | Does not exist |
| Keeping a volunteer operator set alive for decades | The best-known attempt died of money and inattention with working software |

### 10.4 What could honestly be claimed if the prototype works

- "A name changes owner only with the signatures of the current owner and of the recipient, in one step, and every node checks this for itself."
- "After a transfer, the old owner's and old administrators' signatures stop working. Demonstrated, including for operations signed before the transfer and sent after it."
- "No single operator can alter ownership, and no single operator can stop or censor the registry. Fewer than a third of the witnesses, acting together, cannot create two histories."
- "Tested on a simulated network with crashed, slow and lying witnesses." (Say *simulated*.)
- "No token, and no payment to transfer a name."
- "Every node holds the full, verified history. If the witnesses disappear, the registry does not: anyone can carry it on from the last final state."
- "The consensus rules are the published Streamlet rules, whose safety has been machine-checked by others in Agda." (Only if the two added rules are excluded from the sentence.)
- On novelty: "an open, tokenless, self-verifying name registry with two-phase transfers, built into an operating system's peer-to-peer layer". That is integration, not a new technique. The idea is Szabo's of 1998. I found no maintained Rust implementation of Streamlet other than this one.

### 10.5 What should NOT be claimed

| Do not say | Because |
|---|---|
| "Decentralized", "trustless", "nobody controls it" without qualification | Whoever writes the genesis document chooses the witnesses |
| "Censorship-resistant" | Two of four witnesses can censor without leaving evidence |
| "Secured by blockchain" in a way that suggests Bitcoin-style security | It is a four-member consortium |
| "Permanent", "for ever", "unstoppable", "cannot be seized" | It lasts as long as its operators do; a court can reach operators and resolvers |
| "`mycompany.ai` is yours", "works on the internet", "replaces the DNS" | It is a different name that looks the same |
| "Atomic settlement", "smart-contract escrow", "trustless sales" | Not achievable without a payment asset on the ledger |
| "Recovery protects your name if your key is stolen" | As designed it does not |
| "Fair", "squat-proof", "first come, first served is fair" | Scripts come first |
| "Formally verified" about this implementation | The proof covers the published rules' safety, not this code, not the silence rule, not liveness |
| "Solves Zooko's triangle" | It adds a trust assumption, as every ledger does |
| "Legal proof of ownership", "GDPR-compliant" | Neither has been examined, and the second looks doubtful |
| "Works between independently operated nodes" on the strength of the simulation alone | Independence is a fact about operators, not about tests |
## 11. Where sources disagree

**On the design questions**

| Question | One side | Other side |
|---|---|---|
| Who should be able to cancel a recovery | The owner alone (Safe RecoveryHub, Candide) | Not the owner alone: a majority of owner plus guardians (Argent), or only a higher-ranked key (did:plc) |
| Whether global names are a sensible goal | Yes, with a ledger (Namecoin, ENS, Handshake) | No: "GNS does not support names that are simultaneously global, secure, and memorable" (RFC 9498) |
| Whether `.eth` names can be seized | ENS: ownership of `.eth` is "locked" | Namecoin's FAQ: "The DAO can still seize domains" |
| Whether ownership of a name should ever lapse | Unstoppable Domains: never | Buterin: open-ended ownership of a finite resource is "incompatible with fairness across long time horizons" |
| How severe the ENS "seller changes the resolver before sale" issue is | The reporter: high or critical | ENS staff: low |
| Whether cross-chain exchange is impossible | Zamyatin et al., abstract: impossible without a trusted third party | Their Theorem 1 covers asynchrony only; with timing assumptions swaps exist (Herlihy) |
| Whether blockchain names are "domain names" under the US cybersquatting statute | The statutory text is broad ("other domain name registration authority") | Commentary: "far from clear". No ruling |

**On Streamlet and consensus**

| Question | One side | Other side |
|---|---|---|
| Honest-leader epochs needed for progress | Five (the paper's theorem) | Four, by model checking, unproven (Losa) |
| Whether synchronised clocks are required | Required (Bamboo, Malkhi) | Any mechanism that eventually synchronises epochs suffices (Losa) |
| Who can skew Tendermint's block time | "> 1/3" (design note ADR-071); "cannot arbitrarily influence" (specification) | Two 2026 advisories showed less than a third could increase it or halt the chain |
| Whether Sui still has a consensus-free path | Its November 2025 blog describes one | The repository since January 2026 says it is disabled |
| Whether Tendermint is "optimistically responsive" | Malachite's README says so | CometBFT waits a fixed commit timeout regardless |
| Whether Pod has a main network | Its documentation and live endpoint: yes | A third-party tracker: no |

**On facts and figures**

| Item | Values |
|---|---|
| Namecoin names in the 2015 study | 196,023 (table and blog) or "roughly 120,000" (abstract) |
| ENS names | About 905,000 `.eth` names (official, Oct 2026) or "1.6M active names" (a 2025 quarterly report, not verified); definitions probably differ |
| ENS minimum commitment age | 10 minutes (2019 document) or 60 seconds (current) |
| Handshake renewal period | One year (whitepaper) or two (deployed summary). The deployed summary does not mention `CANCEL`; the trading protocol's documentation does |
| Argent security period | 36 or 48 hours |
| Sovrin | "Shut down" (third parties) or "read-only archive" (its own site) |
| EBSI production nodes | 15, 20 or 29 |
| 2026 round applications | 1,663 submitted, 1,616 paid, 1,615 at reveal, 1,610 confirmed: ICANN's own figures at different dates |
| Did Unstoppable Domains apply for its own suffixes | No (Domain Name Wire, quoting the company); some trackers still list intent |
| `.ai` revenue for 2025 | US$70, 85 or 93 million by outlet |
| The May 2024 address-poisoning loss | US$68 to 71 million; share returned reported as half, over 90%, or all |
| UK payee-name checking, effect | 59% fewer wrong-account claims, which the regulator attributes to a vendor publication, not its own data |
| Certificate Transparency maximum merge delay | 24 hours by convention; Chrome's current page caps it at 4 hours for older logs and 1 minute for new ones |
| did:webvh version 1.0 | March or August 2025 |
| Quad9 ruling in Germany | Final or not |
| openraft licence | MIT or Apache-2.0 (README) versus Apache-2.0 only (GitHub's field) |

**Corrections to the premises I was given**

- The Bamboo paper's authors are Gai, Farahbakhsh, Niu, Feng, Beschastnikh and Duan.
- No Ivy, Coq, Isabelle or Lean proof of Streamlet was found. The mechanised proof is in Agda. Bythos (Coq) does not cover Streamlet (search summary only).
- The Sovrin shutdown notice is dated 8 Feb 2025, not 2024.
- The EDPB blockchain guidelines of April 2025 were a consultation draft; the final text is dated 7 Jul 2026.
- ENS did not build Namechain. It was cancelled on 6 Feb 2026 and ENSv2 runs on Ethereum itself.
- Sui's owned-object fast path, which the question cites as a system built on the consensus-number result, was disabled in January 2026. Linera has ceased operations.
- Malachite's crates are now `arc-malachitebft-*`. `commonware-consensus` has no `threshold_simplex` module in its current release.
- The `.ai` agreement with Identity Digital was announced in October 2024; the IANA record still names the Government of Anguilla as manager.
- I found no documented scam in which an ENS seller kept the controller role, and no 2018–2019 single-pool majority on Namecoin (the documented majorities are 2014–2016).
- The Unstoppable `.wallet` litigation ended without any ruling on the merits.

## Appendix: limits of this research

**What I did not do**

- I did not read or run the implementation. Every "the design does / does not" refers to the first version of the design.
- I did not check any Rust crate against the project's licence allow-list or minimum compiler version. Versions and licences in section 3.4 are from the crates.io API and repository pages.
- I did not verify legal sources against official texts where the official site failed (see below), and I give no legal opinion.

**Things stated from memory or inference**

- That Namecoin sub-domains have no separate on-chain owner.
- The scale of did:plc ("tens of millions").
- The date and stack of ENS's original Namechain announcement.
- Section 5.6: that a leaked look-alike query for a name under `.ai` returns the real domain's records. It follows from how resolvers work; I found no write-up of that exact case.
- Section 4.5: the analysis of old-key attacks on a tokenless permissioned chain. No source addresses that case.
- Section 3.2: that the published protocol has no bound on stored messages.
- Sections 2.3, 3.5, 3.6, 8.4 and 9 as a whole.

**Main items not verified**

- The Streamlet paper itself (blocked); protocol text is from the co-author's textbook chapter.
- The paper's own statement of message complexity and its remarks on practicality.
- Han, Lin and Yu's paper text (blocked); the "free option" result is from its abstract page and secondary citations.
- Whether ENS, D3 or Freename applied in the 2026 ICANN round; which strings Solana-related applicants filed.
- Whether a final report of ICANN's 2026 study group on alternative naming systems exists.
- The activation date of Sui's fast-path removal on its main network.
- Who holds upgrade authority over the ENSv2 contracts.
- Whether the Handshake reserved-name claim window has closed.
- The Argent security period; whether Safe's recovery is built on the Zodiac delay module.
- Safari's handling of unknown suffixes; Opera's support for alternative names in 2026.
- Real usage of EBSI; the state of other Indy networks.
- Share of users who configure social recovery; which multi-signature thresholds people use.
- Many items marked "(S)" in section 5, including the final outcomes of *True Names v. GoDaddy*, *Hermès v. Rothschild* and the Pertsev appeal.

**Sites that blocked or failed**

- HTTP 403: eprint.iacr.org (PDFs; abstract pages loaded), dl.acm.org, core.ac.uk, law.justia.com, icannwiki.org, support.argent.xyz, help.coinbase.com, bleepingcomputer.com, research.polyu.edu.hk, cryptoslate.com, cloudflare.com/learning, research.aalto.fi.
- Refused by the fetch tool: web.archive.org (so Zooko's 2001 essay and Swartz's 2011 post were not read at source).
- Empty or error pages: eur-lex.europa.eu (empty body), one icann.org group page (500), the Spanish data-protection authority's English page (500), drops.scamsniffer.io, qmro.qmul.ac.uk.
- Connection or certificate errors: aaronsw.com, grothoff.org, orbilu.uni.lu.
- Bot walls or rate limits: dblp.org, Semantic Scholar.
- Timeouts: researchr.org, webee.technion.ac.il, users.ece.cmu.edu.
- Not found: an escrow.com page, an Unstoppable Domains help page, one safe.global post.
- Several PDFs could not be read by the fetch tool. Some were read with a rough text extractor, which lost symbols in tables (noted at the Simplex comparison in 3.2); others were not read at all (the ECB Stella report, the UK regulator's consultation paper, the IMC 2024 ENS paper beyond its abstract).

**Privacy of the research**

- The search queries and requests contained no project, user or machine detail. The sub-searches were given the same rule and reported keeping it.
