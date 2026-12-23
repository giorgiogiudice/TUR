<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# tur-networkd

The daemon of TUR Network. The component [`tur-network`](../tur-network)
decides everything a node does and does nothing itself; this program carries
its bytes. It connects this computer with the nodes it trusts, keeps the state
files, and answers other programs of the same person on a Unix socket. The
same program is the command line for that socket.

The transport is [iroh](https://github.com/n0-computer/iroh) 1.7.0: QUIC
connections that are dialled by Ed25519 key. The key is that of the node, so
the identity iroh proves is the node identifier.

Status: an experiment, not in the image. It is written without a compiler
(ADR-0005) and built by CI only. **Proven by** `exp-network` run 51368267157 at
commit 4f5d763: green as committed, 144 tests (109 unit, 7 with whole daemons on
loopback, 13 with the ledger of names, 1 with a relay, 5 with sealed sites, 9 with
sites and the gateway). Before sealed sites: run 51255306781 at 05d20af, 129 tests.
Before the ledger of names: run 51234066928 at f56ae4f, 90 tests. The
simulated routers of `tests/nat`: runs 51225103517, 51227722689, 51234890429,
51263296689 and, with the ledger of names, 51265837835. The first and the fourth
were red because of the harness; the others held in full. All of it on
single CI machines, never between two real computers, and the gateway never with a
browser. The experiment with routers has never had a sealed site.

## What it never does

- **It opens no network socket before `enabled` and `listen` are both true.**
  Until then it runs and answers on the control socket, and that is all.
  `disable` closes every connection and the socket.
- **It contacts no server that is not in its own settings.** No relay, no
  discovery service and no public name server. There is no list of default
  servers. A relay another node names is used only if it is in the settings
  here too. The name of a relay in the settings is looked up with the name
  servers of the system.
- **It accepts no relay whose certificate it cannot check.** For a relay with a
  certificate no public authority signed, `run --relay-ca FILE` names the
  certificate (PEM). It is accepted in addition to the public authorities.
- **It shows a sealed site to no browser**, and writes no read key to its log, an
  error or a status. It prints one only for `site read-key show`.
- **It logs no secret and no message.** Nodes are written as fingerprints
  unless `--verbose-ids` is given.
- **It trusts nobody because of a ticket alone**, unless the invitation was made
  with `--no-confirm`. A person compares six digits first.
- **It serves browsers only on this computer**, and only if it was started with
  `--gateway`. An address others could reach is refused.
- **It follows no ledger of names** unless it was started with `--names-ledger`,
  and lets strangers connect only with `--names-witness`. It never has the key
  of a person who owns a name.
- **It does not run as root**, except with `--allow-root`, which is there for
  tests in network namespaces.

`src/lib.rs` says where each of these is enforced.

## Two daemons by hand

Each needs a key and the two settings. Change settings only while the daemon
is stopped: it reads them when it starts, and would write over the change.

```sh
for n in a b; do
  tur-network   --state-dir /tmp/tur-$n identity init
  tur-network   --state-dir /tmp/tur-$n settings set enabled true
  tur-network   --state-dir /tmp/tur-$n settings set listen true
  mkdir -m 700 /tmp/run-$n
done
tur-networkd run --state-dir /tmp/tur-a --control /tmp/run-a/s --label A --allow-loopback --bind 127.0.0.1:0 &
tur-networkd run --state-dir /tmp/tur-b --control /tmp/run-b/s --label B --allow-loopback --bind 127.0.0.1:0 &

tur-networkd --control /tmp/run-a/s invite --role peer > /tmp/run-a/ticket
tur-networkd --control /tmp/run-b/s join - --role peer --no-wait < /tmp/run-a/ticket
tur-networkd --control /tmp/run-b/s pairings
tur-networkd --control /tmp/run-a/s pairings
tur-networkd --control /tmp/run-a/s confirm NODE-ID-OF-B
tur-networkd --control /tmp/run-b/s send NODE-ID-OF-A "Hello"
tur-networkd --control /tmp/run-a/s mailbox
```

Both people see the same digits in `pairings`. If they differ, somebody else
used the ticket: use `reject`, and make a new one. A ticket is a secret until it
is used. Without `--no-wait`, `join` shows the digits itself and waits.

## Commands

Everything but `run` asks a daemon that is running. All but `watch` take
`--json`. `tur-networkd help` has every option.

| Command | |
|---|---|
| `run` | the daemon; `--gateway 127.0.0.1:PORT` serves browsers |
| `status`, `watch`, `shutdown` | how it is, what happens, stop |
| `enable`, `disable` | take part or not |
| `invite`, `join`, `pairings`, `confirm`, `reject` | pairing |
| `peers`, `peer set`, `revoke` | who is trusted, what they may do, and in which failure domain they are |
| `send`, `mailbox` | messages |
| `site create`, `site publish DIR --site NAME` | the key of a site, and its next version |
| `site list`, `site status`, `operations` | what there is, and what is being done |
| `site fetch`, `site unpin` | a copy of a site for oneself, and its end |
| `site replicate --copies N`, `site withdraw` | copies on other nodes, and the end of a site |
| `site export`, `site import` | a site as a directory, to carry it on a disk |
| `site create --sealed`, `site share`, `site unshare`, `site rotate`, `site reseal`, `site open`, `site read-key show/take` | a site that only chosen nodes can read, see [below](#sealed-sites) |
| `settings show`, `settings set` | the two settings about sealed sites |
| `hosting status`, `hosting set` | how much is kept for others |
| `store status` | what is stored, and why |
| `names status`, `names contact add/remove/list` | how far the ledger of names is here, and where its witnesses are |
| `names resolve NAME`, `names show NAME`, `names history NAME` | what a name shows, whose it is, and what happened to it |
| `names submit FILE`, `names wait OPERATION`, `names tracked` | hand in a signed operation, and see what becomes of it |
| `names witness-init --names-ledger GENESIS_FILE` | without a daemon: say that this node has never voted on the ledger, see [below](#the-first-start-of-a-witness) |
| `names state export FILE` | write what is verified here for `tur-names op … --state` |
| `names offers KEY` | the names that are offered to somebody |

A peer may fetch only after `peer set NODE --abilities connect,message,blob-fetch`.
To keep sites for a node, it needs `blob-store` here, and `hosting set --on`.

`site publish`, `fetch`, `export` and `import` answer at once with the number of
an operation; with `--wait` they return when it has ended. `site status` says
how many hosts **answered an audit** within the last day. That is not the number
of copies that will be there tomorrow. Hosts with the same failure-domain label
count once.

## Sites in a browser

```sh
tur-networkd run --gateway 127.0.0.1:8088
# http://<site identifier>.localhost:8088/
```

- Each site has a host name of its own, so for the browser it is another origin
  and cannot read what others have stored.
- Only `<site identifier>.localhost`, and with a ledger `<name>.localhost`, with
  the port of the gateway is answered.
  Any other name gets 421, also an IP address. That is what stops a page
  elsewhere whose name is pointed at this computer (DNS rebinding).
- Only the current version of sites that were published, fetched or imported
  here is served. What is kept for others is not, nor what was withdrawn.
- Paths are looked up in the manifest of the site, never in the file system.
  Every piece is checked against its content identifier before it is sent. If
  the store is damaged, the answer breaks off.
- Only GET and HEAD. A page may load only from its own site
  (`Content-Security-Policy: default-src 'self'`), so scripts and styles inside
  the HTML do not run, and neither does WebAssembly.
- There is no password. **Every user of this computer can read the sites**
  through the gateway.
- The browser has to know that names below `localhost` are this computer. Not
  every browser does.

`src/gateway.rs` has the exact rules and codes.

Without `--control`, the socket is `$XDG_RUNTIME_DIR/tur-network/control.sock`.
Without `--state-dir`, the state is where `tur-network` has it.

## Sealed sites

Status: **an experiment, for test data only**, until a cryptographer has read the
[design](../../docs/architecture/tur-network-private-data.md). Nobody has.

**Shown** by run 51368267157 at commit 4f5d763, with up to four whole daemons in one
process on loopback: two hosts without a key keep a site, and one of them is enough for a
reader when the publisher is gone; no path, title, key or beginning of a file is in what the hosts were
sent and stored, nor a key in a log; a reader who is taken away keeps the old version and
does not get the new one; the gateway does not tell that a sealed site is here; nothing is
sealed while the key cannot be written; a site stays sealed when the list of sealed sites
is lost.

**Not shown:** two computers, routers, a browser, speed, and that the construction is
sound. The tests take what is sent where it is handed to the transport, so they say
nothing about the wire. They use the control socket: of the commands below only `site
read-key show`, `site read-key take` and `site unpin --yes` ran as typed commands.

The files of a sealed site, their names and its title are encrypted before they are
stored. Nodes that keep copies see how large it is, when it changes and who fetches it.
What it says can be read only by the nodes that the publisher's node gives the read
key.

```sh
# The publisher:
tur-networkd site create diary --title "My diary" --sealed
tur-networkd site publish ./diary --site diary --wait
tur-networkd site share diary --with NODE
tur-networkd peer set NODE --abilities connect,message,blob-fetch
# The reader:
tur-networkd settings set sealed_keys true
tur-networkd site fetch SITE --wait
tur-networkd site open SITE --to ./diary --wait
```

| Command | What it does, and what it does not |
|---|---|
| `site create NAME --sealed` | A site is sealed from the beginning or never. `site publish` then needs no word for it, and never publishes it open |
| `site share SITE --with NODE` | The node is given the key when it is connected and asks. **It also needs `blob-fetch`**, here or at a node with a copy, and `sealed_keys` switched on |
| `site unshare SITE --with NODE --yes` | No more keys from the next version on. The node keeps what it has, and can read later every part that is the same as in a version it could read |
| `site rotate SITE` | The same content as the next version, under a new key, at once |
| `site reseal SITE [--directory DIR] --yes` | Other keys for everything. It is all stored again and sent again to every node |
| `site open SITE --to DIR` | The files, readable, in a new directory that only you can enter. For one file: `tur-network site cat`, which works while the daemon runs |
| `site read-key show SITE` | Prints the key of the epoch the site is in. **Whoever has it can read every version of that epoch for ever.** It does not open a later epoch: print it again when `site status` shows another one. Whoever loses every key has lost the site |
| `site read-key take` | Takes such a key, as one line of the standard input. A version for it has to be known here |
| `settings set sealed_keys true` | Ask for keys and keep them. `false` deletes those of the sites of others |
| `settings set hosting_sealed VALUE` | For whom sealed sites are hosted: `nobody`, `own-nodes` (the default) or `everyone-allowed`. **Fewer than before deletes the copies of the others** |

- What cannot be undone is refused without `--yes`, with `TUR-NETWORK-CTRL-006` and
  the consequences.
- A node of your own with the ability `seal-keys` is given the key of every sealed site.
- **A version is published only after its key is on the disk.** If `sealed-keys.json`
  or `sealed-sites.json` cannot be written, publishing fails and says so.
- **That a site is sealed goes wherever its secret key goes.** The key file says it
  (`"sealed":true`), also after `tur-network site key export` and `import`, and no
  program signs an open version with such a key. It is also in `sealed-sites.json`, and
  beside the key in `sites/SITE.sealed.json`, with the title and the directory the site
  was published from. If the key file or that last file is damaged, the site is not
  published. Without the last file `site publish` asks for a `--title`.
- **A key file that was made before 23 December 2026 does not say it**, and none can be
  changed. Move the key of such a site only with its package and that file.
- `tur-network site publish`, which works while the daemon is stopped, refuses a site
  that any of the three calls sealed.
- `site unpin` deletes the read keys of a sealed site with the copy. If the copy can be
  read here, it needs `--yes`: the keys come back only from the publisher's node or from
  a printed key. `tur-network site unpin` gives up the copy without asking.
- `site read-key take` reads the key from the standard input and takes no argument,
  because every user of the computer can see the arguments of a running program.
- The gateway answers for a sealed site exactly as for a site it has never heard of,
  so that no program on the computer learns from it that the site is here. The log
  says `gateway_refused` with `TUR-NETWORK-SEAL-009`, at most once a minute for a site.
- `site import` does not replace a version that can be read by one that cannot, unless
  `--replace-readable` is given.

## Names

Status: an experiment, off unless asked for. **Proven by** `tests/names.rs` in run
51255306781 at commit 05d20af: 12 tests with up to four witnesses and three
followers, each a whole daemon with its own key and state directory, over real QUIC
on loopback, **in one process on one CI machine**, with epochs of 400 ms. They show:

- the demonstration of the owner's brief, with four witnesses and with one of them
  never started: registration, offer, acceptance, old signatures refused, the site
  still served, a new site of the new owner under the same name, one history;
- with two of four witnesses nothing becomes final, and with a third it goes on;
- a follower that restarts knows what it knew, and the gateway shows nothing until
  enough witnesses confirmed it;
- a witness that is stopped and started three times contradicts itself in no epoch
  that another one noticed;
- a node that is cut off gets 503 from its gateway after the limit;
- a follower, and a node without a ledger, refuse the protocol to strangers; a
  witness closes a connection that floods it or sends what it may not;
- the exported state is all that the offline program needs for an offer and its
  acceptance, and a name goes on showing one version of a site; both with the text
  commands below;
- a witness whose directory was deleted is silent for 66 epochs while the other three
  go on, also over a restart, and then its vote is needed and given;
- `names witness-init` refuses wherever a witness has left something.

And by the phase P10 of [`tests/nat`](tests/nat/README.md#p10-a-name-changes-hands), run
51265837835 at commit 07674d5: the story of the brief once more, between **separate
processes** in network namespaces of one machine, with the followers behind simulated
routers, one witness killed with `SIGKILL`, another stopped, a follower cut off, and
every operation signed by the program `tur-names`. Epochs of one second.

**Not shown:** independent computers or operators, a real network, a witness that lies
(only the simulation of `tur-names` has those; that a proof of broken rules is kept has
unit tests only), clocks that disagree, 64 guests at once, a full queue, epochs of the
usual two seconds, sub-names and recovery with daemons, and a browser.

A ledger says who owns which name and which site it shows. The rules are those of
[`tur-names`](../tur-names); this daemon carries them.

```sh
# On a computer whose node is a witness in the genesis document, once, on a new
# ledger and before the first start:
tur-networkd names witness-init --names-ledger genesis.json
# And then:
tur-networkd run --bind 192.0.2.7:4433 --names-ledger genesis.json --names-witness
# On any other:
tur-networkd run --names-ledger genesis.json --names-contact NODE@192.0.2.7:4433 \
    --gateway 127.0.0.1:8088
# http://<name>.localhost:8088/
```

- **A follower** dials the witnesses it has addresses of and lets nobody connect.
  It keeps all blocks, checks every signature, and answers from its own copy.
- **A witness** is a follower that also votes, and lets everybody connect. The
  daemon refuses to be one if its node is not in the genesis document.
- **Nothing looks for witnesses.** Whoever gives you the genesis document also
  gives you their addresses: `NODE@ADDRESS[,ADDRESS…]`, with an address like in
  `status`, or the URL of a relay that is also in the settings here. The witnesses
  need the addresses of each other too. They are kept until they are removed.
- **No key of an owner comes here.** Operations are made and signed with
  `tur-names op …`, on any computer, and handed in with `names submit`. `names
  show` tells the epoch and the version to sign for. A registration can be handed
  in together with its announcement; it is kept here until nobody can use it to be
  faster, also over a restart.

```sh
tur-names op register-commit --name mycompany.tur.alt --key alice.json \
    --genesis genesis.json --salt-file salt.txt --out announce.json
tur-names op register --name mycompany.tur.alt --key alice.json \
    --genesis genesis.json --salt-file salt.txt --target SITE --out register.json
tur-networkd names submit announce.json
tur-networkd names submit register.json
tur-networkd names wait OPERATION --timeout 120
```

For everything on a name that exists, `tur-names` takes the epoch, the version and
the identifiers from a saved state:

```sh
tur-networkd names state export state.json
tur-names op transfer-start --name mycompany.tur.alt --key alice.json \
    --state state.json --to BOBS-KEY --out offer.json
tur-networkd names submit offer.json
```

The daemon gives the state it has verified, and the command writes the file, open
to its owner only: the file belongs to whoever asks, and the daemon writes nowhere
but in its own directories. A saved state that is there is replaced, any other file
is left alone. While enough witnesses do not confirm what is here, nothing is
exported (`TUR-NETWORK-NAMES-009`), except with `--even-if-stale`. Export again
after each operation: the next one is made for the next version.

### A name that shows one version

`site status` and `site list` print the current version as `pin: NUMBER:RECORD`, and
`names show` does so if the site is on this computer. `tur-names` takes that:

```sh
tur-networkd site status home
tur-names op set-target --name mycompany.tur.alt --key alice.json --state state.json \
    --target SITE --pin NUMBER:RECORD --out target.json
```

Otherwise a node keeps the newest version of a site only. A version that a name
shows is kept as well, on every node that follows the ledger and has the site,
**if it is still there when the name shows it**. So let the name show it first, wait
until that is recorded, and publish the next version then. A node that fetches the
site later gets the newest version only, and its gateway answers 404 with
`TUR-NETWORK-NAMES-012`. A version that was withdrawn is not kept and not served.

### The first start of a witness

A witness must not vote twice in an epoch, so it has to know what it has voted
for. If there is no record of that on the disk, it may be new, or its directory
was lost. The daemon cannot tell which, so it takes it for lost: the witness starts
**silent**. It passes on, answers and says how far it is, but it neither votes nor
proposes until

1. 66 epochs have passed, which is about two minutes with epochs of two seconds;
   and
2. enough **other** witnesses have said after that how far they are, and it has all
   that they have. Enough is the number that has to agree, or all others if there
   are fewer.

`names status` says so (`silent_until`, the last epoch of the window, and
`silent_for`, which is `window` or `statements`), and the log has
`names_witness_silent`, and `names_witness_votes` when it is over. To start the
daemon again does not shorten it.

Only a person can know that a witness is new. This command says it, once for each
witness of a new ledger, while the daemon does not run:

```sh
tur-networkd names witness-init --names-ledger genesis.json [--state-dir DIR]
```

**Whoever runs it says: "this node has never voted on this ledger."** Nothing
checks that. If it is false, the witness can vote twice in one epoch, and with
others that do the same it can make two histories final. Witnesses that see two such
votes keep them as a proof, signed by this node. If you are not sure, do not run it:
nothing needs it, and without it the witness only begins later.

It refuses with `TUR-NETWORK-NAMES-014` if a witness of this ledger has left
anything here: votes, blocks or proofs, damaged or not. So it is also too late for it
once the witness was started without it. As for the daemon, `--allow-root` is needed
to run it as root.

**With four witnesses, one that is gone for good and one that lost its store stop
the ledger.** The silent one has to hear all three others, and one of them never
speaks. Two votes are not enough, and it stays like that until the set of witnesses
changes, **which is not built**. The same is true with up to five witnesses: each of
the others has to be heard once.

The silence does not help against an *older* copy of the directory, which looks like
a good one; a clock that is more than 64 epochs behind after the loss; or a ledger
with a single witness, which has nobody to ask.

### Whom you trust

The witnesses are fixed, and whoever wrote the genesis document chose them. If a
third of them or fewer do not keep to the rules, they can neither forge an
operation nor make two histories final. More than a third are enough to keep out
the operations of somebody for as long as they like, and a third or more that sign
two histories can make both final. A follower checks everything and shows how
fresh its view is. The README of `tur-names` has the whole list of limits.

### How fresh an answer is

Every answer about names says as of when enough witnesses confirmed it. A
computer that is cut off goes on answering, with a time that stands still. **The
gateway stops**: if the last confirmation is older than `--names-max-stale` seconds
(600 without it), or there was none since the start, a name gets 503. A site under
its own identifier is served as before.

With a name, the gateway sends `TUR-Name`, `TUR-Site`, `TUR-Name-Epoch` and
`TUR-Names-Verified-As-Of` (Unix milliseconds). It never fetches a site because of a
request: if it is not here, the answer is 404 with the identifier to fetch. If the
name shows one version only, that one is served or none.

### On the wire

The protocol name is `tur/ledger/1`, on the same socket. A follower does not offer
it. One stream, opened by the side that dialled; messages of `tur-names` as JSON,
each after its length as four bytes. Codes of a closed connection: 1 not wanted, 3
replaced, 4 too many guests, 5 stopping, 6 too many messages, 7 against the
protocol, 8 silent.

A node that is not a witness is a guest: 64 at once, 64 KiB for a message, and in a
minute 120 messages (or six for each epoch, if that is more), among them 30
operations (or two for each epoch). The next message is read when the one before it
was dealt with and at most 256 KiB wait to be sent. Witnesses have only the limits
of the protocol.

### On the disk

`names/<ledger>/` in the state directory; `src/names/store.rs` describes it. A vote
is on the disk before it is sent. If that fails, the witness stops. **Never restore
an old copy of the directory of a witness.** It would not know what it has signed
since, and nothing here can notice that. If the directory is lost, or `votes.json` in
it, start the witness as it is: it is [silent at first](#the-first-start-of-a-witness).
If its blocks are damaged, the daemon does not start as a witness and says which file
it is; then delete the directory `witness` and start again.

If a witness signs two things for the same epoch, the other witnesses that see it
keep both statements with their signatures in `evidence/`: one file for each
witness and epoch, never written again, at most 64. `names status` says how many
there are and which is the newest. Nobody is told, and nothing follows from it by
itself.

### Known limits

- **A browser keeps cookies and storage for a name.** After a transfer, the site of
  the new owner can read what the site of the old one stored in the same browser.
- Somebody with 64 keys can take all places for guests of a witness. There is no
  limit for an address. All attempts to connect share one limit of 32 at a time,
  also with those of the core.
- The queue of a witness holds 1,024 operations. Whoever makes many keys can fill
  it, and others are refused until there is room.
- A follower sets no limit to how many messages a witness sends it, only to their
  size. A hostile witness can keep it busy.
- The history grows for ever, and a witness keeps it twice.
- Clocks that differ by about an epoch stop the ledger. Nothing here sets them.
- "As of" is the time by the clocks of the witnesses, and the gateway compares it
  with the clock of this computer. A clock here that is slow makes an old answer
  look fresh.
- An old copy of the directory of a witness is not noticed. Only the epoch it
  starts in is safe.
- With up to five witnesses, one that lost its store comes back only when every
  other one is there. `names status` does not say which of them it has heard.
- Nobody is told anything: not of an offer, a recovery, a change that waits or a
  name that expires. `names offers` and `names show` answer when they are asked.
  There is no command for all recoveries or renewals of a key.
- Names are public and can be guessed. Another user of this computer can learn
  through the gateway which of the sites behind them are here.
- A witness sees which node asks it and what it hands in, but not which names it
  looks up: a follower has all of them.
- One witness that breaks the rules in 64 epochs fills the room for proofs. Those
  against others are then only counted and logged.
- **Anybody with a name can let it show a version of your site**, and your node then
  keeps that version: at most 64 versions in all. Somebody can also take these 64
  places. The bytes are not limited.
- A version a name shows is found through the records of the site. They are the last
  256, and those before a gap are forgotten: a node that was away while several
  versions came out can lose the version the name shows. Then it answers 404.
- Exporting the state takes the task of the ledger as long as it takes to write all
  names down. On a witness of a large ledger that can cost a vote.

## Control protocol

One JSON object for each line. `src/control.rs` is the reference for methods,
parameters and results, `src/notices.rs` for the events of `subscribe`, and
`src/errors.rs` for the codes of this program.

```json
{"v":1,"id":7,"method":"send","params":{"to":"…","body":"Hello"}}
{"v":1,"id":7,"ok":true,"result":{"message_id":"…"}}
```

## Between two nodes

- One QUIC connection for each pair of nodes, with the protocol name `tur/1`.
- Each stream of the core is one bidirectional QUIC stream. Its first frame is
  `Open`, from the side that opens it. A stream that does not send it within 10
  seconds is reset.
- Which protocols there are is the core's business. The one for read keys,
  `tur/key/1`, is a stream like the others.
- If two nodes dial each other at the same time, the connection dialled by the
  node with the lower identifier stays.
- A connection is closed with one of these codes: 1 not wanted, 2 collision, 3
  replaced, 4 busy, 5 stopping. A revoked node and an unknown one both get 1.
- A frame is taken from a stream only after the node has dealt with the one
  before and at most 1 MiB waits to be written there. So a peer that asks for
  much and reads slowly waits, and fills no memory.
- Limits: 32 streams the other side opened for each connection, 8 MiB waiting on
  a stream, 30 seconds without progress when writing, `max_peers` + 8 connections, 8 of them with nodes that
  are not trusted, 10 000 messages in the mailbox.

## What peers learn

**Every trusted node is told all addresses of this one, including those on the
local network.** Two computers in one house find each other that way without
any server. It also tells a peer elsewhere how that network is numbered.
Loopback addresses are left out unless `--allow-loopback` is given.

Known limits:

- A relay cannot read anything, but it sees which nodes talk to each other,
  when, and how much.
- A node identifier never changes, and whoever can watch an attempt to connect
  can see it.

## If a node gets another address

A node that starts again on another port still has the saved addresses of its
peers and dials them, so they find each other as long as one of the two stayed
where it was. On that connection it sends its new address. If both have moved
at the same time and they have no relay in common, they do not find each other;
a new ticket helps.

## Not implemented

- Finding nodes in the local network (mDNS). The setting `lan_discovery` has no
  effect.
- Finding nodes anywhere else, other than through addresses that were exchanged.
- Encryption of what is stored, but for sealed sites. Whoever can read the disk can
  read the sites, and also the sealed ones whose key is on it.
- A lock for the file with the read keys, and a way back after every key is lost.
- Going on with a fetch after a restart. Blobs that are there are not fetched
  again, but the fetch has to be asked for again.
- In the gateway: parts of a file (`Range`), so a long video cannot be skipped
  in; `Date`; the character set in `Content-Type`.
- Through the daemon: other names for a site, and exporting the key of a site.
  `tur-network` can do that while the daemon is stopped.
- Finding the witnesses of a ledger, and fetching a site because a name shows it.
- systemd units, and a place in the system image.
- Evidence that hole punching works through real routers. An experiment with
  simulated ones is in [`tests/nat`](tests/nat/README.md); it is started by
  hand.

## Tests

`tests/loopback.rs` runs whole daemons in one process on 127.0.0.1, and
`tests/sites.rs` does so with sites, hosts, the gateway and the digits.
`tests/sealed.rs` does it with sealed sites: hosts without a key, readers that come and
go, and state files that cannot be written. It searches what the daemons sent, stored
and logged for keys and plain text. Two fields in `config.rs` (`Testing`) let a test
record frames and log lines; no argument and no setting leads there. They are compiled
into every build, and one of them keeps read keys in memory: they have to move behind a
feature before the daemon holds real data.
`tests/names.rs` runs four witnesses and up to three followers, with short epochs.
`tests/relay.rs` runs two that have no direct address, with a relay in the test
process. The setting that accepts the certificate of that relay exists only if
iroh is built with its feature `test-utils`, which is a dependency for tests
only, and nothing on the command line or in the settings leads to it.
`tests/nat` is a separate experiment on network namespaces, with a relay of its
own (`tur-test-relay`, built only with the feature `nat-test`).
