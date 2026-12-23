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
(ADR-0005) and built by CI only. **Proven by** `exp-network` run 51234066928 at
commit f56ae4f: green as committed, 90 tests (73 unit, 7 with whole daemons on
loopback, 1 with a relay, 9 with sites and the gateway). The simulated routers of
`tests/nat`: runs 51225103517, 51227722689 and 51234890429; the last two held in
full, the first failed one check because of a packet of the harness. All of it on
single CI machines, never between two real computers, and the gateway never with a
browser.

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
- **It logs no secret and no message.** Nodes are written as fingerprints
  unless `--verbose-ids` is given.
- **It trusts nobody because of a ticket alone**, unless the invitation was made
  with `--no-confirm`. A person compares six digits first.
- **It serves browsers only on this computer**, and only if it was started with
  `--gateway`. An address others could reach is refused.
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
| `hosting status`, `hosting set` | how much is kept for others |
| `store status` | what is stored, and why |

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
- Only `<site identifier>.localhost` with the port of the gateway is answered.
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
- Encryption of what is stored. Whoever can read the disk can read the sites.
- Going on with a fetch after a restart. Blobs that are there are not fetched
  again, but the fetch has to be asked for again.
- In the gateway: parts of a file (`Range`), so a long video cannot be skipped
  in; `Date`; the character set in `Content-Type`.
- Through the daemon: other names for a site, and exporting the key of a site.
  `tur-network` can do that while the daemon is stopped.
- systemd units, and a place in the system image.
- Evidence that hole punching works through real routers. An experiment with
  simulated ones is in [`tests/nat`](tests/nat/README.md); it is started by
  hand.

## Tests

`tests/loopback.rs` runs whole daemons in one process on 127.0.0.1, and
`tests/sites.rs` does so with sites, hosts, the gateway and the digits.
`tests/relay.rs` runs two that have no direct address, with a relay in the test
process. The setting that accepts the certificate of that relay exists only if
iroh is built with its feature `test-utils`, which is a dependency for tests
only, and nothing on the command line or in the settings leads to it.
`tests/nat` is a separate experiment on network namespaces, with a relay of its
own (`tur-test-relay`, built only with the feature `nat-test`).
