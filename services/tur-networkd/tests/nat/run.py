#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Whole TUR Network daemons behind simulated home routers.

    sudo /usr/bin/python3 run.py --output DIR --daemon FILE --core FILE --relay FILE --names FILE
    sudo /usr/bin/python3 run.py --output DIR --phases P0
    python3 run.py --verdict DIR
    python3 run.py --self-test

README.md in this directory says what is measured and what it does not show.
The first form is the whole experiment; with --without-names the phases about
names are left out, and --names is not needed. The second checks only that this
machine can simulate the network, and needs no program that has to be compiled.
The third reads the results of a run again and answers with its exit code; the
fourth checks the parts of this file that need no network.

Exit code: 0 if every selected phase ran and every assertion held, 1 if an
assertion failed (a result), 2 if the harness failed (no result), 3 if a
selected phase did not run.

Python 3.12, standard library only. Needs root, and ip, nft, conntrack and
tcpdump.
"""

from __future__ import annotations

import argparse
import base64
import contextlib
import dataclasses
import http.client
import json
import os
import pathlib
import random
import re
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time
import traceback
from collections import Counter

# ----- What is simulated ---------------------------------------------------

PREFIX = "tur-"
INET = PREFIX + "inet"
RELAY_NS = PREFIX + "relay"
RELAY = "203.0.113.10"
RELAY_URL = f"https://{RELAY}/"
RELAY_PORT = 443
# Two hosts on the "internet" that the harness itself speaks from.
HOST_A = "203.0.113.100"
HOST_B = "203.0.113.101"
NUMBERS = (1, 2, 3, 4)
ROUTERS = {f"203.0.113.{number}": f"r{number}" for number in NUMBERS}
# What r2 is renumbered to in P7.
SECOND_ADDRESS = "203.0.113.22"
ROUTERS[SECOND_ADDRESS] = "r2"
# The witnesses of the ledger of names (P10). Like the relay they have no router
# in front. Their addresses are known here before anything is sent from them.
WITNESS_NUMBERS = (1, 2, 3, 4)
WITNESSES = {f"203.0.113.{10 + number}": f"w{number}" for number in WITNESS_NUMBERS}
LEDGER_PORT = 4433
TEST_ADDRESSES = {RELAY, HOST_A, HOST_B, *ROUTERS, *WITNESSES}
RANDOMISING = {3}
# Nobody has this address, and no router has a route to it: whoever asks for a
# name is seen in the counter `outside` of the router.
NOWHERE = "198.51.100.53"

ROUTER_KIND = {
    "preserving": "source NAT with `masquerade`: keeps the source port when it is free, and the "
                  "same one for every destination; lets in only what answers something that went "
                  "out to exactly that address and port",
    "randomising": "source NAT with `masquerade random`: a new random port for each destination "
                   "(\"symmetric\"); filters like the others",
}

# Where the gateway of each daemon listens, in the namespace of its node.
GATEWAY_PORT = 8088
SITE_BYTES = 2 * 1024 * 1024

# The ledger of names alone is some hundred packets a second while it runs. If
# the capture ended at this number, P8 would prove nothing.
CAPTURE_PACKETS = 600_000
SNAP = 96
DEFAULT_DELAY_MS = 20
# For all phases but those about names, which bring their own limits with them.
TOTAL_SECONDS = 13 * 60

RELAY_CONTACT = "node-relay"
DIRECT = "router-router"
LEDGER = "node-witness"
AMONG_WITNESSES = "witness-witness"
WITNESS_RELAY = "witness-relay"
HARNESS = "harness"
LINK_LOCAL = "link-local, cannot be routed"
STRANGER = "stranger"

# What the kernel of the relay's namespace answers while no relay runs there:
# a reset to who connects, and "port unreachable" to who asks for its address.
KERNEL_ANSWERS = {"tcp rst", "tcp rst+ack", "icmp 3/3"}


def router(number: int) -> str:
    return f"{PREFIX}r{number}"


def node_ns(number: int) -> str:
    return f"{PREFIX}n{number}"


def witness_ns(number: int) -> str:
    return f"{PREFIX}w{number}"


def witness_address(number: int) -> str:
    return f"203.0.113.{10 + number}"


def inside_address(number: int) -> str:
    return f"192.168.{number}.10"


def outside_address(number: int) -> str:
    return f"203.0.113.{number}"


NAMESPACES = [INET, RELAY_NS, *map(router, NUMBERS), *map(node_ns, NUMBERS), *map(witness_ns, WITNESS_NUMBERS)]


def ruleset(number: int) -> str:
    """The rules of a home router. A new packet from outside is dropped in
    `input` and not only in `forward`: it is addressed to the router itself,
    and if it were accepted there, connection tracking would remember it and
    give the answer of the node behind it another port. Home routers drop it
    as well."""
    masquerade = "masquerade random" if number in RANDOMISING else "masquerade"
    return f"""table inet tur {{
    counter outside {{
    }}
    counter unsolicited {{
    }}
    set outside_addresses {{
        type ipv4_addr
        flags dynamic
        size 1024
        timeout 1h
    }}
    chain watching {{
        type filter hook prerouting priority raw; policy accept;
        iifname "lan" ip daddr != {{ 192.168.0.0/16, 203.0.113.0/24 }} counter name "outside" add @outside_addresses {{ ip daddr }}
    }}
    chain to_router {{
        type filter hook input priority filter; policy drop;
        iifname "lo" accept
        ct state established,related accept
        iifname "lan" accept
        counter name "unsolicited" drop
    }}
    chain through_router {{
        type filter hook forward priority filter; policy drop;
        ct state established,related accept
        iifname "lan" oifname "wan" accept
        counter name "unsolicited" drop
    }}
    chain leaving {{
        type nat hook postrouting priority srcnat; policy accept;
        oifname "wan" {masquerade}
    }}
}}
"""


def cut_off_rules() -> str:
    """Keeps the node behind a router from the witnesses and from nobody else.
    A table of its own, so that it can be taken away as a whole. It comes before
    the rule that lets in what belongs to a connection."""
    addresses = ", ".join(WITNESSES)
    return f"""table inet cutoff {{
    counter withheld {{
    }}
    chain before_the_others {{
        type filter hook forward priority -10; policy accept;
        ip daddr {{ {addresses} }} counter name "withheld" drop
        ip saddr {{ {addresses} }} counter name "withheld" drop
    }}
}}
"""


# ----- What can go wrong ---------------------------------------------------


class HarnessError(Exception):
    """The experiment itself did not work. Says nothing about the daemon."""


class PhaseTimeout(BaseException):
    """A phase used up its time. Not an Exception, so that nothing that
    handles errors on the way swallows it."""


class NotRun(Exception):
    """A phase that has nothing to work on."""


class BrokeOff(NotRun):
    """A phase that ended early because something that was expected was not so."""


# ----- Running programs ----------------------------------------------------

TICKET = re.compile(r"tur-pair:[^\s\"',]+")


# The secret keys of the people in P10, as their files have them. They are made
# in the run and own nothing outside it, and are treated like real ones.
OWNER_SECRETS: set[str] = set()


def redact(text: str) -> str:
    """Tickets are secrets until they are used, and the keys of owners always."""
    for secret in OWNER_SECRETS:
        text = text.replace(secret, "OWNER-KEY-REDACTED")
    return TICKET.sub("tur-pair:REDACTED", text)


def run(*command: str, text: str | None = None, seconds: float = 15,
        check: bool = True, environment: dict | None = None) -> subprocess.CompletedProcess:
    """Runs a program to its end. If it fails, the error names the command and
    what it said on standard error, never what it printed."""
    shown = redact(" ".join(command))
    try:
        done = subprocess.run(command, input=text, capture_output=True, text=True,
                              timeout=seconds, env=environment,
                              stdin=subprocess.DEVNULL if text is None else None)
    except FileNotFoundError as error:
        raise HarnessError(f"{command[0]} is not installed") from error
    except subprocess.TimeoutExpired as error:
        raise HarnessError(f"no end after {seconds} s: {shown}") from error
    if check and done.returncode != 0:
        raise HarnessError(f"exit code {done.returncode}: {shown}: {redact(done.stderr).strip()[:600]}")
    return done


def within(namespace: str, *command: str, **options) -> subprocess.CompletedProcess:
    return run("ip", "netns", "exec", namespace, *command, **options)


def poll(seconds: float, look, interval: float = 0.5):
    """The first true value of `look`, or None when the time is over."""
    end = time.monotonic() + seconds
    while True:
        value = look()
        if value:
            return value
        if time.monotonic() >= end:
            return None
        time.sleep(interval)


def await_or_fail(what: str, seconds: float, look, interval: float = 0.5):
    value = poll(seconds, look, interval)
    if not value:
        raise HarnessError(f"after {seconds} s still not: {what}")
    return value


# ----- Sockets in other namespaces -----------------------------------------


@contextlib.contextmanager
def entered(namespace: str):
    """This thread is in the namespace. A socket stays in the one it was
    created in."""
    here = os.open("/proc/thread-self/ns/net", os.O_RDONLY)
    try:
        there = os.open(f"/run/netns/{namespace}", os.O_RDONLY)
        try:
            os.setns(there, os.CLONE_NEWNET)
            try:
                yield
            finally:
                os.setns(here, os.CLONE_NEWNET)
        finally:
            os.close(there)
    finally:
        os.close(here)


def udp(namespace: str, address: str, port: int) -> socket.socket:
    with entered(namespace):
        made = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    made.bind((address, port))
    return made


def receive_all(listener: socket.socket, seconds: float, enough: int = 1000) -> list[tuple[bytes, tuple]]:
    """What arrives within this time, or until there is enough."""
    end = time.monotonic() + seconds
    got: list[tuple[bytes, tuple]] = []
    while len(got) < enough:
        left = end - time.monotonic()
        if left <= 0:
            break
        listener.settimeout(left)
        try:
            got.append(listener.recvfrom(2048))
        except TimeoutError:
            break
    return got


def send_to(sender: socket.socket, data: bytes, target: tuple) -> None:
    """An address nothing leads to is one of the things that are measured."""
    with contextlib.suppress(OSError):
        sender.sendto(data, target)


def tcp_answers(namespace: str, address: str, port: int) -> bool:
    with entered(namespace):
        probe = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    with probe:
        probe.settimeout(3)
        try:
            probe.connect((address, port))
        except OSError:
            return False
        return True


def browse(namespace: str, host: str, path: str) -> tuple[int, dict, bytes]:
    """What a browser in the namespace gets from the gateway there."""
    connection = http.client.HTTPConnection("127.0.0.1", GATEWAY_PORT, timeout=20)
    try:
        with entered(namespace):
            connection.connect()
        connection.request("GET", path, headers={"Host": host})
        answer = connection.getresponse()
        return answer.status, dict(answer.getheaders()), answer.read()
    except (OSError, http.client.HTTPException) as error:
        # Also an answer that ends too early. A result, not a fault of the test.
        return 0, {}, f"{type(error).__name__}: {error}".encode()
    finally:
        connection.close()


# ----- The capture ---------------------------------------------------------


@dataclasses.dataclass(frozen=True)
class Packet:
    """A line of the capture. `length` is the whole packet, not what was kept
    of it. `payload` is what programs sent in it, over TCP or UDP."""
    time: float
    protocol: str
    source: str
    target: str
    length: int
    payload: int = 0
    note: str = ""


IP_PROTOCOLS = {1: "icmp", 6: "tcp", 17: "udp"}
TCP_FLAGS = {0x01: "fin", 0x02: "syn", 0x04: "rst", 0x10: "ack"}


def dotted(raw: bytes) -> str:
    return ".".join(str(byte) for byte in raw)


def parse_frame(when: float, frame: bytes, length: int) -> Packet:
    kind = struct.unpack("!H", frame[12:14])[0] if len(frame) >= 14 else 0
    if kind == 0x0800 and len(frame) >= 34:
        protocol = IP_PROTOCOLS.get(frame[23], f"ip-{frame[23]}")
        header = (frame[14] & 15) * 4
        inside = frame[14 + header:]
        # A packet the kernel did not cut yet can be too long for the field.
        size = (struct.unpack("!H", frame[16:18])[0] or length - 14) - header
        payload, note = 0, protocol
        if protocol == "udp":
            payload = size - 8
        elif protocol == "tcp" and len(inside) >= 14:
            payload = size - (inside[12] >> 4) * 4
            flags = "+".join(name for bit, name in TCP_FLAGS.items() if inside[13] & bit)
            note = f"tcp {flags}"
        elif protocol == "icmp" and len(inside) >= 2:
            note = f"icmp {inside[0]}/{inside[1]}"
        return Packet(when, protocol, dotted(frame[26:30]), dotted(frame[30:34]), length, payload, note)
    if kind == 0x0806 and len(frame) >= 42:
        return Packet(when, "arp", dotted(frame[28:32]), dotted(frame[38:42]), length)
    return Packet(when, f"ethernet-{kind:04x}", "?", "?", length)


def parse_capture(raw: bytes) -> list[Packet]:
    """Reads a pcap file. The last record may be incomplete, because tcpdump
    may be writing it."""
    if len(raw) < 24:
        return []
    for order in "<", ">":
        if struct.unpack(order + "I", raw[:4])[0] == 0xA1B2C3D4:
            break
    else:
        raise HarnessError("the capture is not a pcap file with microseconds")
    if struct.unpack(order + "I", raw[20:24])[0] & 0xFFFF != 1:
        raise HarnessError("the capture is not one of Ethernet")
    packets = []
    place = 24
    while place + 16 <= len(raw):
        seconds, micros, kept, length = struct.unpack(order + "IIII", raw[place:place + 16])
        place += 16
        if place + kept > len(raw):
            break
        packets.append(parse_frame(seconds + micros / 1e6, raw[place:place + kept], length))
        place += kept
    return packets


def is_link_local(address: str) -> bool:
    """Whether no router passes on what is sent there: 224.0.0.0/24 (RFC 5771)
    and the two broadcast addresses of the test's internet."""
    return address.startswith("224.0.0.") or address in ("255.255.255.255", "203.0.113.255")


def classify(packet: Packet) -> str:
    """Who speaks with whom, from the point of view of the internet."""
    if packet.source in TEST_ADDRESSES and is_link_local(packet.target):
        return LINK_LOCAL
    ends = {packet.source, packet.target}
    # A host looks whether its own address is taken with the source 0.0.0.0.
    if packet.protocol == "arp":
        ends.discard("0.0.0.0")
    if not ends <= TEST_ADDRESSES:
        return STRANGER
    if packet.protocol == "arp" or ends & {HOST_A, HOST_B}:
        return HARNESS
    if ends & WITNESSES.keys():
        # A witness is given no relay, so the first of these must not happen.
        if RELAY in ends:
            return WITNESS_RELAY
        return AMONG_WITNESSES if ends <= WITNESSES.keys() else LEDGER
    if RELAY in ends:
        return RELAY_CONTACT
    return DIRECT


def pairs(packets: list[Packet]) -> list[dict]:
    """Packets and bytes for each pair of addresses."""
    count: Counter = Counter()
    size: Counter = Counter()
    for packet in packets:
        key = (classify(packet), packet.protocol, packet.source, packet.target)
        count[key] += 1
        size[key] += packet.length
    return [
        {"class": key[0], "protocol": key[1], "from": key[2], "to": key[3],
         "packets": count[key], "bytes": size[key]}
        for key in sorted(count)
    ]


def way_of(direct: int, relayed: int, payload: int) -> str:
    """Which way messages of `payload` bytes went, given what programs sent
    between the two routers (UDP) and between them and the relay (TCP, which is
    how nodes talk through it). Messages that go through the relay are seen
    there twice."""
    if direct >= payload and relayed < payload / 2:
        return "direct"
    if relayed >= 2 * payload and direct < payload / 2:
        return "relayed"
    return "mixed"


def sent_ways(packets: list[Packet], routers: set[str]) -> tuple[int, int]:
    """What programs sent between two routers, and between them and the relay,
    in bytes. Attempts to connect and questions for the own address are not in
    it: they cannot carry a message."""
    direct = sum(packet.payload for packet in packets
                 if packet.protocol == "udp" and {packet.source, packet.target} == routers)
    relayed = sum(packet.payload for packet in packets
                  if packet.protocol == "tcp" and classify(packet) == RELAY_CONTACT
                  and routers & {packet.source, packet.target})
    return direct, relayed


def relay_contact(packets: list[Packet]) -> dict:
    """What came from the address of the relay, and what went to it, by kind."""
    found = {}
    for name, side in ("from_relay", "source"), ("to_relay", "target"):
        chosen = [packet for packet in packets
                  if classify(packet) == RELAY_CONTACT and getattr(packet, side) == RELAY]
        found[name] = {"packets": len(chosen), "bytes": sum(packet.length for packet in chosen),
                       "kinds": dict(Counter(packet.note for packet in chosen)),
                       "tcp_payload": sum(packet.payload for packet in chosen if packet.protocol == "tcp"),
                       "udp_payload": sum(packet.payload for packet in chosen if packet.protocol == "udp")}
    return found


def way_opened(packets: list[Packet], one: str, other: str) -> float | None:
    """When a packet got from each of two routers through the other one for the
    first time. A router lets a packet in once its own node sent one to where
    that comes from; the first before that is lost."""
    between = [packet for packet in packets
               if packet.protocol == "udp" and {packet.source, packet.target} == {one, other}]
    first = {router: next((packet.time for packet in between if packet.source == router), None)
             for router in (one, other)}
    if None in first.values():
        return None
    through = [next((packet.time for packet in between
                     if packet.source == router and packet.time > first[opposite]), None)
               for router, opposite in ((one, other), (other, one))]
    return None if None in through else max(through)


class Capture:
    """tcpdump on the bridge that is the internet, for the whole run."""

    def __init__(self, directory: pathlib.Path):
        # The profile of AppArmor for tcpdump lets it write only such names.
        self.file = directory / "internet.pcap"
        self.log = directory / "tcpdump.log"
        self.process: subprocess.Popen | None = None

    def start(self) -> None:
        with self.log.open("ab") as log:
            self.process = subprocess.Popen(
                ["ip", "netns", "exec", INET, "tcpdump", "-i", "br0", "-n", "-U", "-s", str(SNAP),
                 "-B", "8192", "-c", str(CAPTURE_PACKETS), "-Z", "root", "-w", str(self.file)],
                stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)

        def ready() -> bool:
            if self.process.poll() is not None:
                raise HarnessError(f"tcpdump ended: {self.log.read_text(errors='replace')[:400]}")
            return self.file.exists() and self.file.stat().st_size >= 24

        await_or_fail("tcpdump captures", 10, ready, 0.2)

    def between(self, start: float, end: float) -> list[Packet]:
        # tcpdump gets the packets of up to a second at once.
        wait = end + 1.5 - time.time()
        if wait > 0:
            time.sleep(wait)
        return [packet for packet in self.all() if start <= packet.time <= end]

    def all(self) -> list[Packet]:
        return parse_capture(self.file.read_bytes()) if self.file.exists() else []

    def stop(self) -> dict:
        """Ends the capture and says whether it is complete."""
        time.sleep(1.5)
        ended_early = self.process.poll() is not None
        if not ended_early:
            self.process.send_signal(signal.SIGINT)
            try:
                self.process.wait(10)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait(5)
        text = self.log.read_text(errors="replace")
        found = {"ended_early": ended_early}
        for name, words in (("captured", "captured"), ("received", "received by filter"),
                            ("dropped_by_kernel", "dropped by kernel")):
            count = re.search(rf"(\d+) packets? {words}", text)
            found[name] = int(count.group(1)) if count else None
        return found


# ----- Programs under test -------------------------------------------------


def clean_environment(home: pathlib.Path) -> dict:
    """Nothing of the runner reaches the programs, such as a proxy."""
    return {"PATH": "/usr/sbin:/usr/bin:/sbin:/bin", "HOME": str(home), "LANG": "C.UTF-8"}


def json_lines(path: pathlib.Path) -> list[dict]:
    found = []
    if path.exists():
        for line in path.read_text(errors="replace").splitlines():
            with contextlib.suppress(ValueError):
                value = json.loads(line)
                if isinstance(value, dict):
                    found.append(value)
    return found


class Program:
    """A program in a namespace that runs in the background."""

    def __init__(self, namespace: str, log: pathlib.Path, home: pathlib.Path):
        self.namespace = namespace
        self.log = log
        self.home = home
        self.process: subprocess.Popen | None = None

    def launch(self, *command: str) -> None:
        with self.log.open("ab") as log:
            # `ip netns exec` replaces itself, so this is the program itself.
            self.process = subprocess.Popen(
                ["ip", "netns", "exec", self.namespace, *command],
                stdin=subprocess.DEVNULL, stdout=log, stderr=log,
                env=clean_environment(self.home), start_new_session=True)

    def alive(self) -> bool:
        return self.process is not None and self.process.poll() is None

    def end(self, how: signal.Signals, seconds: float = 15) -> None:
        if not self.alive():
            return
        self.process.send_signal(how)
        try:
            self.process.wait(seconds)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait(5)

    def events(self, since: float = 0) -> list[dict]:
        return [line for line in json_lines(self.log) if line.get("time_ms", 0) >= since * 1000]


class Relay(Program):
    """The relay of this experiment, and the only server there is."""

    def __init__(self, lab: Lab):
        home = lab.work / "relay"
        home.mkdir(mode=0o700)
        super().__init__(RELAY_NS, lab.output / "relay.log", home)
        self.binary = str(lab.options.relay)
        run(self.binary, "certificate", "--address", RELAY, "--directory", str(home),
            environment=clean_environment(home))
        self.certificate = home / "relay-certificate.pem"

    def start(self) -> float:
        began = time.time()
        self.launch(self.binary, "serve", "--address", RELAY, "--directory", str(self.home))

        def ready():
            if not self.alive():
                raise HarnessError("the relay ended; see relay.log")
            return any(line["event"] == "ready" for line in self.events(began) if "event" in line)

        await_or_fail("the relay is ready", 20, ready, 0.2)
        return began

    def clients(self, since: float) -> set[str]:
        """The fingerprints of the nodes that connected since then."""
        return {line["node"] for line in self.events(since) if line.get("event") == "client_connected"}


class Node(Program):
    """One daemon with a state directory of its own. It is asked and told
    things only through the program's own commands."""

    kind = "n"
    settings = (("enabled", "true"), ("listen", "true"), ("relays", RELAY_URL))

    def __init__(self, lab: Lab, number: int, life: int = 1):
        # Where it is: the same for every node that is ever there. The name is not:
        # after P3 the node at n1 is called n1-3.
        self.place = f"{self.kind}{number}"
        self.name = self.place if life == 1 else f"{self.place}-{life}"
        home = lab.work / self.name
        home.mkdir(mode=0o700)
        super().__init__(f"{PREFIX}{self.kind}{number}", lab.output / f"{self.name}.log", home)
        self.lab = lab
        self.number = number
        self.binary = str(lab.options.daemon)
        self.state = home / "state"
        self.control = home / "run" / "control.sock"
        self.control.parent.mkdir(mode=0o700)
        self.fingerprint = ""
        # What it is started with to follow the ledger of names (P10).
        self.names: list[str] = []
        # How many messages the others have sent to it.
        self.expected = 0
        self.id: str = json.loads(self.core("identity", "init", "--json"))["node"]
        for setting, value in self.settings:
            self.core("settings", "set", setting, value)

    def core(self, *arguments: str) -> str:
        return run(str(self.lab.options.core), "--state-dir", str(self.state), *arguments,
                   environment=clean_environment(self.home)).stdout

    def network(self) -> list[str]:
        """The options about the network it is in."""
        return ["--relay-ca", str(self.lab.relay.certificate), "--gateway", f"127.0.0.1:{GATEWAY_PORT}"]

    def start(self) -> float:
        began = time.time()
        self.launch(self.binary, "run", "--state-dir", str(self.state), "--control", str(self.control),
                    "--label", self.name, "--allow-root", *self.network(), *self.names)

        def answers():
            if not self.alive():
                raise HarnessError(f"the daemon {self.name} ended; see its log")
            return self.control.exists() and self.ask("status", check=False)

        status = await_or_fail(f"the daemon {self.name} answers", 20, answers, 0.2)
        self.id = status["node"]
        self.fingerprint = status["fingerprint"]
        return began

    def ask(self, *arguments: str, text: str | None = None, check: bool = True):
        done = run(self.binary, "--control", str(self.control), *arguments, "--json", text=text,
                   check=check, environment=clean_environment(self.home))
        if done.returncode != 0:
            return None
        try:
            return json.loads(done.stdout)
        except ValueError as error:
            raise HarnessError(f"{self.name}: the answer to {arguments[0]} is not JSON") from error

    def decision(self, *arguments: str) -> dict:
        """What became of an operation on a name. These commands print it, and
        then end with a failure if it was refused or is not decided."""
        done = run(self.binary, "--control", str(self.control), "names", *arguments, "--json",
                   check=False, environment=clean_environment(self.home))
        try:
            return json.loads(done.stdout)["submission"]
        except (ValueError, KeyError, TypeError) as error:
            raise HarnessError(f"{self.name}: names {arguments[0]} says nothing about the operation: "
                               f"{redact(done.stderr).strip()[:400]}") from error

    def status(self) -> dict:
        return self.ask("status")

    def peer(self, other: Node) -> dict:
        """What it says about its connection with the other node."""
        for peer in self.status()["peers"]:
            if peer["node"] == other.id:
                return peer
        return {}

    def trusts(self, other: Node) -> bool:
        return any(entry["node"] == other.id and entry["revoked_at"] is None
                   for entry in self.ask("peers")["peers"])

    def waiting(self, other: Node) -> dict:
        """The pairing with the other node that waits for a person."""
        return next((entry for entry in self.ask("pairings")["pairings"]
                     if entry["node"] == other.id), {})

    def path(self, other: Node) -> str:
        peer = self.peer(other)
        return peer.get("path") or "none" if peer.get("link") == "connected" else "none"

    def mailbox(self) -> list[dict]:
        answer = self.ask("mailbox", "--limit", "1000")
        if answer["remaining"]:
            raise HarnessError(f"{self.name}: there are more messages than can be read")
        return answer["messages"]

    def address_book(self) -> set[str]:
        """The nodes it has a signed address record of, from its state."""
        path = self.state / "address-book.json"
        try:
            return {record["signer"] for record in json.loads(path.read_text())["records"]}
        except FileNotFoundError:
            return set()

    def about(self, other: Node, since: float) -> list[dict]:
        """The lines of its log that name the other node."""
        return [line for line in self.events(since) if line.get("peer") == other.fingerprint]


class Witness(Node):
    """A daemon that is a witness of the ledger of names. It is on the internet
    without a router, and has no relay and no gateway."""

    kind = "w"
    settings = (("enabled", "true"), ("listen", "true"))

    def network(self) -> list[str]:
        return ["--bind", f"{witness_address(self.number)}:{LEDGER_PORT}"]


@dataclasses.dataclass
class Sent:
    """A message that was handed to a daemon."""
    id: str
    sender: Node
    receiver: Node
    body: str
    phase: str


# ----- The experiment ------------------------------------------------------


class Lab:
    """The network, the programs in it and the results."""

    def __init__(self, options: argparse.Namespace):
        self.options = options
        self.output = pathlib.Path(options.output).resolve()
        self.output.mkdir(parents=True, exist_ok=True)
        self.work = pathlib.Path(tempfile.mkdtemp(prefix="tur-nat-"))
        self.began = time.monotonic()
        self.relay: Relay | None = None
        self.capture: Capture | None = None
        self.nodes: dict[int, Node] = {}
        self.programs: list[Program] = []
        self.sent: list[Sent] = []
        # When n1 and n2 used their last ticket.
        self.paired_at = 0.0
        # What n1 and n2 sent each other as soon as they were paired.
        self.first: dict = {}
        self.story: Story | None = None
        self.seconds = TOTAL_SECONDS + sum(limit for name, _, limit, _ in PHASES
                                           if name in NAMES_PHASES and name in options.phases)
        self.phase = ""
        self.record: dict = {}
        self.results = {
            "experiment": "N3, simulated home routers",
            "evidence": "one machine, one kernel, network namespaces; not independent machines",
            "ip_version": "IPv4 only; IPv6 is switched off in every namespace",
            "routers": {f"r{number}": ROUTER_KIND["randomising" if number in RANDOMISING else "preserving"]
                        for number in NUMBERS},
            "left_out": ["an own node that trusts the third node too, and so may use the record it is given"],
            "environment": {},
            "selected": options.phases,
            "phases": [],
        }
        self.save()

    def save(self) -> None:
        path = self.output / "results.json"
        temporary = path.with_suffix(".tmp")
        temporary.write_text(redact(json.dumps(self.results, indent=2, ensure_ascii=False)) + "\n")
        temporary.replace(path)

    def left(self) -> float:
        return self.seconds - (time.monotonic() - self.began)

    # What a phase writes down.

    def check(self, name: str, held: bool, measured=None) -> bool:
        """An assertion of the experiment. That it fails is a result."""
        self.record["assertions"].append({"name": name, "held": bool(held), "measured": measured})
        print(f"  {'held  ' if held else 'FAILED'} {name}" + ("" if held else f": {redact(str(measured))}"),
              flush=True)
        self.save()
        return bool(held)

    def given(self, name: str, held, measured=None) -> None:
        """Something the harness itself has to bring about. If it is not so, the
        experiment is broken, and nothing is learned about the daemon."""
        self.check(name, held, measured)
        if not held:
            self.record["assertions"][-1]["setup"] = True
            self.save()
            raise HarnessError(f"the test did not set up what it needs: {name}")

    def not_judged(self, name: str, why: str) -> None:
        """An assertion for which there is nothing to look at. It neither held
        nor failed."""
        self.record["assertions"].append({"name": name, "held": None, "measured": f"not judged: {why}"})
        print(f"  not judged: {name}: {why}", flush=True)
        self.save()

    def measure(self, name: str, value) -> None:
        self.record["measurements"][name] = value
        self.save()

    # The network.

    def build(self) -> None:
        for namespace in NAMESPACES:
            run("ip", "netns", "add", namespace)
            for family in "all", "default":
                within(namespace, "sysctl", "-q", "-w", f"net.ipv6.conf.{family}.disable_ipv6=1", check=False)
            # The bridge would announce that it listens to 224.0.0.106.
            within(namespace, "sysctl", "-q", "-w", "net.ipv4.igmp_link_local_mcast_reports=0", check=False)
            run("ip", "-n", namespace, "link", "set", "lo", "up")
            # `ip netns exec` shows this file as /etc/resolv.conf.
            resolver = pathlib.Path("/etc/netns") / namespace
            resolver.mkdir(parents=True, exist_ok=True)
            (resolver / "resolv.conf").write_text(f"nameserver {NOWHERE}\n")
        run("ip", "-n", INET, "link", "add", "br0", "type", "bridge", "stp_state", "0", "forward_delay", "0")
        # Exists only if something loaded br_netfilter.
        within(INET, "sysctl", "-q", "-w", "net.bridge.bridge-nf-call-iptables=0", check=False)
        for address in HOST_A, HOST_B:
            run("ip", "-n", INET, "addr", "add", f"{address}/24", "dev", "br0")
        run("ip", "-n", INET, "link", "set", "br0", "up")
        self.plug(RELAY_NS, "eth0", "p-relay", RELAY)
        for number in WITNESS_NUMBERS:
            self.plug(witness_ns(number), "eth0", f"p-w{number}", witness_address(number))
        for number in NUMBERS:
            self.plug(router(number), "wan", f"p-r{number}", outside_address(number))
            run("ip", "link", "add", "eth0", "netns", node_ns(number), "type", "veth",
                "peer", "name", "lan", "netns", router(number))
            run("ip", "-n", router(number), "addr", "add", f"192.168.{number}.1/24", "dev", "lan")
            run("ip", "-n", router(number), "link", "set", "lan", "up")
            run("ip", "-n", node_ns(number), "addr", "add", f"{inside_address(number)}/24", "dev", "eth0")
            run("ip", "-n", node_ns(number), "link", "set", "eth0", "up")
            run("ip", "-n", node_ns(number), "route", "add", "default", "via", f"192.168.{number}.1")
            within(router(number), "sysctl", "-q", "-w", "net.ipv4.ip_forward=1")
            within(router(number), "nft", "-f", "-", text=ruleset(number))

    def plug(self, namespace: str, name: str, port: str, address: str) -> None:
        """Connects a namespace to the internet."""
        run("ip", "link", "add", name, "netns", namespace, "type", "veth",
            "peer", "name", port, "netns", INET)
        run("ip", "-n", INET, "link", "set", port, "master", "br0")
        run("ip", "-n", INET, "link", "set", port, "up")
        run("ip", "-n", namespace, "addr", "add", f"{address}/24", "dev", name)
        run("ip", "-n", namespace, "link", "set", name, "up")

    def delay(self) -> str:
        """Every packet that leaves a router, the relay or a witness is late. Not every
        kernel of the runners has the module; the experiment works without."""
        milliseconds = self.options.delay_ms
        if milliseconds == 0:
            return "none"
        for namespace, name in [(RELAY_NS, "eth0"), *((router(number), "wan") for number in NUMBERS),
                                *((witness_ns(number), "eth0") for number in WITNESS_NUMBERS)]:
            done = within(namespace, "tc", "qdisc", "add", "dev", name, "root", "netem",
                          "delay", f"{milliseconds}ms", check=False)
            if done.returncode != 0:
                if namespace != RELAY_NS:
                    raise HarnessError(f"the delay works only in some places: {done.stderr.strip()}")
                return f"none: {done.stderr.strip()[:200]}"
        return f"{milliseconds} ms on leaving each router, the relay and each witness, one way"

    def remove(self) -> None:
        """Ends everything. Nothing here may keep the rest from being done."""
        processes = [program.process for program in self.programs]
        if self.capture:
            processes.append(self.capture.process)
        for process in processes:
            if process is not None and process.poll() is None:
                with contextlib.suppress(OSError, subprocess.TimeoutExpired):
                    process.kill()
                    process.wait(5)
        remove_network()
        shutil.rmtree(self.work, ignore_errors=True)

    def evidence(self) -> None:
        """The state of every router after a phase."""
        directory = self.output / self.phase
        directory.mkdir(exist_ok=True)
        for number in NUMBERS:
            for name, command in ("nft", ["nft", "list", "ruleset"]), ("conntrack", ["conntrack", "-L"]):
                done = within(router(number), *command, check=False)
                (directory / f"r{number}.{name}.txt").write_text(done.stdout + done.stderr)

    # Nodes and messages.

    def add_node(self, number: int, life: int = 1) -> Node:
        node = Node(self, number, life)
        self.programs.append(node)
        self.nodes[number] = node
        node.start()
        return node

    def await_addresses(self, node: Node, seconds: float = 30) -> tuple[bool, bool, list[str]]:
        """Whether it has the relay, and the address its router gives it."""
        own = outside_address(node.number) + ":"

        def known():
            addresses = node.status()["addresses"]
            return (RELAY_URL in addresses, any(address.startswith(own) for address in addresses), addresses)

        poll(seconds, lambda: all(known()[:2]))
        return known()

    def show_codes(self, inviter: Node, joiner: Node, role: str) -> tuple[str, float]:
        """The driver carries a ticket from one node to the other, as two people
        would, and waits until both show six digits. Returns the ticket, and
        when it was used."""
        ticket = inviter.ask("invite", "--role", role)["ticket"]
        used = time.time()
        joiner.ask("join", "-", "--role", role, text=ticket)
        codes = []

        def shown():
            codes[:] = [inviter.waiting(joiner).get("short_code"), joiner.waiting(inviter).get("short_code")]
            return all(codes)

        if not self.check(f"{inviter.name} and {joiner.name} show a code within 30 s", poll(30, shown, 0.05),
                          {"seconds": round(time.time() - used, 1)}):
            raise NotRun("the two nodes did not get as far as the codes")
        if not self.check("both show the same code", codes[0] == codes[1]):
            inviter.ask("reject", joiner.id)
            raise NotRun("the codes differ, so a person would not confirm")
        self.check("nobody is trusted before a person confirmed it",
                   not inviter.trusts(joiner) and not joiner.trusts(inviter))
        return ticket, used

    def pair(self, inviter: Node, joiner: Node, role: str = "peer") -> float:
        """Pairs two nodes: the codes are read on both sides and compared, and
        the inviter confirms. Returns when the ticket was used."""
        _, used = self.show_codes(inviter, joiner, role)
        inviter.ask("confirm", joiner.id)
        confirmed = time.time()

        def paired():
            sides = inviter.peer(joiner), joiner.peer(inviter)
            return all(side.get("trusted") and side.get("link") == "connected" for side in sides)

        done = poll(30, paired, 0.05)
        self.check(f"{inviter.name} and {joiner.name} are paired and connected within 30 s", done,
                   {"seconds": round(time.time() - confirmed, 1)})
        if not done:
            raise NotRun("the two nodes did not pair")
        return used

    def send(self, sender: Node, receiver: Node, size: int = 40) -> Sent:
        number = len(self.sent) + 1
        body = f"{self.phase} {sender.name} to {receiver.name} number {number} ".ljust(size, ".")
        answer = sender.ask("send", receiver.id, "-", text=body)
        sent = Sent(answer["message_id"], sender, receiver, body, self.phase)
        self.sent.append(sent)
        receiver.expected += 1
        return sent

    def arrived(self, messages: list[Sent], seconds: float) -> bool:
        """Waits until the mailboxes hold as many messages as were sent."""
        receivers = {id(sent.receiver): sent.receiver for sent in messages}.values()
        return bool(poll(seconds, lambda: all(node.status()["mailbox"] >= node.expected
                                              for node in receivers)))

    def delivery(self, messages: list[Sent]) -> dict:
        """How often each message is in the mailbox it was sent to."""
        boxes = {}
        for sent in messages:
            boxes.setdefault(id(sent.receiver), sent.receiver.mailbox())
        missing, repeated, altered = 0, 0, 0
        for sent in messages:
            found = [message for message in boxes[id(sent.receiver)] if message["id"] == sent.id]
            missing += not found
            repeated += len(found) > 1
            altered += any(message["body"] != sent.body or message["from"] != sent.sender.id
                           for message in found)
        return {"sent": len(messages), "missing": missing, "repeated": repeated, "altered": altered}

    def check_delivery(self, name: str, messages: list[Sent], seconds: float) -> bool:
        self.arrived(messages, seconds)
        found = self.delivery(messages)
        return self.check(name, not (found["missing"] or found["repeated"] or found["altered"]), found)

    def exchange(self, one: Node, other: Node, count: int, size: int, pause: float = 0,
                 seconds: float = 30) -> dict:
        """Sends `count` messages each way and finds out from the capture which
        way they went."""
        start = time.time()
        messages = []
        for _ in range(count):
            messages.append(self.send(one, other, size))
            messages.append(self.send(other, one, size))
            time.sleep(pause)
        self.check_delivery(f"{count} messages each way between {one.name} and {other.name} arrive exactly once",
                            messages, seconds)
        end = time.time()
        direct, relayed = sent_ways(self.capture.between(start, end),
                                    {outside_address(one.number), outside_address(other.number)})
        payload = 2 * count * size
        return {"message_bytes": payload, "payload_between_routers": direct, "payload_with_relay": relayed,
                "way_by_capture": way_of(direct, relayed, payload),
                "seconds": round(end - start, 1),
                "path_by_status": [one.path(other), other.path(one)]}

    def first_messages(self, one: Node, other: Node) -> None:
        """3 messages each way as soon as two nodes are paired, when the direct
        path may not be there yet. `first_way` tells which way they went."""
        start = time.time()
        messages = []
        for _ in range(3):
            messages += [self.send(one, other, 8000), self.send(other, one, 8000)]
        self.check_delivery("3 messages each way right after pairing arrive exactly once", messages, 20)
        self.first = {"start": start, "end": time.time()}

    def first_way(self, one: Node, other: Node) -> dict:
        """What the capture says about the messages of `first_messages`."""
        packets = self.capture.between(self.first["start"], self.first["end"])
        routers = {outside_address(one.number), outside_address(other.number)}
        direct, relayed = sent_ways(packets, routers)
        # On its way to the relay each is seen once.
        handed = sum(packet.payload for packet in packets
                     if packet.protocol == "tcp" and packet.source in routers and packet.target == RELAY)
        return {"message_bytes": 6 * 8000, "payload_between_routers": direct, "payload_with_relay": relayed,
                "whole_messages_through_relay_at_most": handed // 8000}

    def need_pair(self) -> tuple[Node, Node]:
        one, other = self.nodes.get(1), self.nodes.get(2)
        if not (one and other and one.alive() and other.alive()
                and one.peer(other).get("link") == "connected"):
            raise NotRun("n1 and n2 are not connected")
        return one, other


def remove_network() -> None:
    listed = subprocess.run(["ip", "netns", "list"], capture_output=True, text=True, timeout=15, check=False)
    present = {line.split()[0] for line in listed.stdout.splitlines() if line.strip()}
    for namespace in NAMESPACES:
        if namespace in present:
            with contextlib.suppress(subprocess.TimeoutExpired):
                subprocess.run(["ip", "netns", "del", namespace], timeout=15, check=False)
        shutil.rmtree(pathlib.Path("/etc/netns") / namespace, ignore_errors=True)


# ----- P0: the network -----------------------------------------------------


def links_in_use(namespace: str) -> set[str]:
    """The interfaces that are up or have an address. A new namespace can hold
    interfaces such as tunl0 that are neither."""
    found = set()
    for link in json.loads(run("ip", "-n", namespace, "-j", "addr", "show").stdout or "[]"):
        if link and ("UP" in link.get("flags", []) or link.get("addr_info")):
            found.add(link["ifname"])
    return found


def check_isolation(lab: Lab) -> None:
    """No namespace has a way out of the test."""
    expected = {INET: {"lo", "br0", "p-relay", *(f"p-r{number}" for number in NUMBERS),
                       *(f"p-w{number}" for number in WITNESS_NUMBERS)},
                RELAY_NS: {"lo", "eth0"}}
    for number in WITNESS_NUMBERS:
        expected[witness_ns(number)] = {"lo", "eth0"}
    for number in NUMBERS:
        expected[router(number)] = {"lo", "lan", "wan"}
        expected[node_ns(number)] = {"lo", "eth0"}
    found = {namespace: links_in_use(namespace) for namespace in NAMESPACES}
    lab.check("no namespace has another interface than those of the test", found == expected,
              {name: sorted(names) for name, names in found.items() if names != expected[name]})
    routes = {}
    for namespace in NAMESPACES:
        shown = run("ip", "-n", namespace, "route", "show", "default").stdout.split()
        routes[namespace] = shown[2] if len(shown) > 2 else None
    wanted = {namespace: None for namespace in NAMESPACES}
    wanted.update({node_ns(number): f"192.168.{number}.1" for number in NUMBERS})
    lab.check("only the nodes have a default route, and it ends at their router", routes == wanted, routes)
    blocked = [run("ip", "-n", router(number), "route", "get", NOWHERE, check=False).returncode != 0
               for number in NUMBERS]
    lab.check("no router knows a way to an address outside the test", all(blocked), blocked)


def classify_router(lab: Lab, number: int) -> dict:
    """What the router does with one port of its node, by measurement."""
    port = 40000 + number
    with (udp(node_ns(number), inside_address(number), port) as node,
          udp(node_ns(number), inside_address(number), port + 1000) as silent,
          udp(INET, HOST_A, 5000) as first, udp(INET, HOST_B, 6000) as second,
          udp(INET, HOST_A, 5001) as other_port, udp(INET, HOST_B, 6001) as other_host):
        seen = []
        for target, listener in ((HOST_A, 5000), first), ((HOST_B, 6000), second):
            send_to(node, b"out", target)
            got = receive_all(listener, 3, 1)
            if not got:
                raise HarnessError(f"nothing gets out through r{number}")
            seen.append(got[0][1])
        send_to(first, b"answer", seen[0])
        send_to(other_port, b"other port", seen[0])
        send_to(other_host, b"other host", seen[0])
        # A port through which nothing went out yet.
        send_to(other_host, b"unasked", (outside_address(number), port + 1000))
        let_in = sorted(data.decode() for data, _ in receive_all(node, 1.5))
        unasked = len(receive_all(silent, 0.2))
    return {"inside_port": port, "outside": [f"{address}:{port}" for address, port in seen],
            "keeps_port": all(outside[1] == port for outside in seen),
            "same_for_both_destinations": seen[0] == seen[1],
            "let_in": let_in, "unasked_let_in": unasked}


def punch(one: int, other: int) -> dict:
    """What hole punching does, with bare UDP: both nodes send to the address
    the other one was seen with, more than once."""
    ports = 42000 + one, 42000 + other
    with (udp(node_ns(one), inside_address(one), ports[0]) as left,
          udp(node_ns(other), inside_address(other), ports[1]) as right,
          udp(INET, HOST_A, 5002) as meeting):
        seen = []
        for sender in left, right:
            send_to(sender, b"here", (HOST_A, 5002))
            got = receive_all(meeting, 3, 1)
            if not got:
                raise HarnessError("a node does not reach the meeting point")
            seen.append(got[0][1])
        for _ in range(3):
            send_to(left, b"punch", seen[1])
            send_to(right, b"punch", seen[0])
            time.sleep(0.2)
        return {"arrived": [len(receive_all(right, 0.5)), len(receive_all(left, 0.5))]}


def p0(lab: Lab) -> None:
    tools = {}
    for name, command in {"kernel": ["uname", "-r"], "nft": ["nft", "--version"], "ip": ["ip", "-V"],
                          "conntrack": ["conntrack", "--version"], "tcpdump": ["tcpdump", "--version"]}.items():
        done = run(*command, check=False)
        tools[name] = ((done.stdout or done.stderr).splitlines() or ["?"])[0]
    lab.results["environment"] = tools
    # Most of them load by themselves or are built in.
    for module in "veth", "bridge", "nf_conntrack", "nf_nat", "nf_tables", "nft_masq", "nft_ct", "sch_netem":
        run("modprobe", "-q", module, check=False)
    remove_network()
    lab.build()
    tools["delay"] = lab.delay()
    lab.capture = Capture(lab.output)
    lab.capture.start()
    began = time.time()

    check_isolation(lab)
    answer = within(node_ns(1), "ping", "-c", "1", "-W", "3", RELAY, check=False)
    lab.check("n1 reaches the address of the relay", answer.returncode == 0, answer.stdout[-300:])
    # Later only daemons speak from the addresses of the witnesses.
    reached = {name: within(namespace, "ping", "-c", "1", "-W", "3", address, check=False).returncode == 0
               for name, namespace, address in [
                   *((f"n1 to w{number}", node_ns(1), witness_address(number)) for number in WITNESS_NUMBERS),
                   ("w1 to w2", witness_ns(1), witness_address(2))]}
    lab.check("n1 reaches the address of every witness, and one witness another", all(reached.values()), reached)
    with (udp(node_ns(1), inside_address(1), 43001) as one, udp(node_ns(2), inside_address(2), 43002) as two):
        for _ in range(3):
            send_to(one, b"private", (inside_address(2), 43002))
        got = len(receive_all(two, 1.5))
    lab.check("n1 does not reach the private address of n2", got == 0, got)

    routers = {number: classify_router(lab, number) for number in NUMBERS}
    lab.measure("routers", {f"r{number}": found for number, found in routers.items()})
    tracked = within(router(1), "conntrack", "-C", check=False)
    if tracked.returncode != 0 or not tracked.stdout.strip().isdigit() or int(tracked.stdout) == 0:
        raise HarnessError(f"nf_conntrack is not available in a namespace: {tracked.stdout} {tracked.stderr}")
    for number, found in routers.items():
        if number in RANDOMISING:
            lab.check(f"r{number} uses another port for another destination",
                      not found["same_for_both_destinations"], found["outside"])
        else:
            lab.check(f"r{number} keeps the port, for both destinations",
                      found["keeps_port"] and found["same_for_both_destinations"], found["outside"])
        lab.check(f"r{number} lets in the answer and nothing else",
                  found["let_in"] == ["answer"] and found["unasked_let_in"] == 0,
                  {"let_in": found["let_in"], "unasked": found["unasked_let_in"]})
    plain = punch(1, 2)
    lab.check("bare UDP gets through r1 and r2 when both sides send", all(plain["arrived"]), plain)
    lab.measure("bare_udp_between_r1_and_r3", punch(1, 3))
    # Proof that the capture sees what one port of the bridge sends another.
    seen = {frozenset((packet.source, packet.target)) for packet in lab.capture.between(began, time.time())}
    lab.check("the capture sees packets between two routers and to the relay",
              frozenset((outside_address(1), outside_address(2))) in seen
              and frozenset((outside_address(1), RELAY)) in seen)
    lab.check("the capture sees packets between a router and a witness and between two witnesses",
              frozenset((outside_address(1), witness_address(1))) in seen
              and frozenset((witness_address(1), witness_address(2))) in seen)


# ----- P1 to P9, and P10 further down --------------------------------------


def p1(lab: Lab) -> None:
    if not lab.capture:
        raise NotRun("there is no network")
    lab.relay = Relay(lab)
    lab.programs.append(lab.relay)
    began = lab.relay.start()
    lab.check("n1 reaches the relay", tcp_answers(node_ns(1), RELAY, RELAY_PORT))
    for number in NUMBERS:
        lab.add_node(number)
    found = {}
    for node in lab.nodes.values():
        has_relay, has_outside, addresses = lab.await_addresses(node)
        found[node.name] = addresses
        lab.check(f"{node.name} has the relay as its home relay", has_relay, addresses)
        lab.check(f"{node.name} learned its address outside from the relay", has_outside, addresses)
    lab.measure("addresses", found)
    wanted = {node.fingerprint for node in lab.nodes.values()}
    here = poll(20, lambda: wanted <= lab.relay.clients(began))
    lab.check("the relay has a connection with every node", here, sorted(lab.relay.clients(began)))


def two_nodes(lab: Lab) -> tuple[Node, Node]:
    one, other = lab.nodes.get(1), lab.nodes.get(2)
    if not (one and other and one.alive() and other.alive()):
        raise NotRun("n1 and n2 do not run")
    return one, other


def p2(lab: Lab) -> None:
    one, other = two_nodes(lab)
    lab.paired_at = lab.pair(one, other)
    lab.first_messages(one, other)
    # The daemon looks once a second, so this can be out of date.
    lab.measure("path_by_status", [one.path(other), other.path(one)])


def rejected(lab: Lab) -> None:
    """n1's person says that the digits are not the right ones. n1 is replaced
    in P3, so the invitation that is left open here goes with it."""
    one, fourth = lab.nodes.get(1), lab.nodes.get(4)
    if not (one and fourth and one.alive() and fourth.alive()):
        raise NotRun("n1 and n4 do not run")
    start = time.time()

    def failures(node: Node, other: Node) -> list[str]:
        return [line["code"] for line in node.about(other, start) if line["event"] == "pairing_failed"]

    ticket, _ = lab.show_codes(one, fourth, "peer")
    one.ask("reject", fourth.id)
    told = poll(20, lambda: failures(one, fourth) and failures(fourth, one), 0.2)
    lab.check("both sides were told that the pairing failed", told)
    lab.check("no pairing waits any more", not one.waiting(fourth) and not fourth.waiting(one))
    lab.check("nobody trusts the other", not one.trusts(fourth) and not fourth.trusts(one))
    # While another invitation is open, a stranger is told that its ticket is
    # of no use. Otherwise it is only turned away, and tries until that expires.
    one.ask("invite", "--role", "peer")
    fourth.ask("join", "-", "--role", "peer", text=ticket)
    del ticket
    again = poll(40, lambda: len(failures(fourth, one)) >= 2, 0.2)
    lab.check("the same ticket is of no use again", again, failures(fourth, one))
    lab.check("still nobody trusts the other, and no pairing waits",
              not (one.trusts(fourth) or fourth.trusts(one) or one.waiting(fourth) or fourth.waiting(one)))
    lab.check("the connection is closed", poll(20, lambda: not one.peer(fourth) and not fourth.peer(one)))
    lab.measure("codes_of_the_failures", {"n1": failures(one, fourth), "n4": failures(fourth, one)})


def direct_timing(lab: Lab, one: Node, other: Node, since: float) -> dict:
    """How long after pairing the direct path was there, in seconds after both
    sides had logged `paired`. Negative means before. The daemons look at the
    path once a second, so their answer is late; the capture is not."""
    logs = [one.about(other, since), other.about(one, since)]

    def first(event: str, path: str | None = None) -> list[float | None]:
        return [next((line["time_ms"] / 1000 for line in lines
                      if line["event"] == event and path in (None, line.get("path"))), None) for lines in logs]

    connected, paired = first("connected"), first("paired")
    if None in connected or None in paired:
        return {"error": "the logs do not say when they were connected and paired"}
    zero = max(paired)

    def after(moment: float | None) -> float | None:
        return None if moment is None else round(moment - zero, 3)

    routers = outside_address(one.number), outside_address(other.number)
    packets = lab.capture.between(since, zero + 2)
    relayed = [packet.time for packet in packets
               if packet.protocol == "tcp" and packet.payload and classify(packet) == RELAY_CONTACT
               and {packet.source, packet.target} & set(routers)]
    return {"connected": after(min(connected)), "paired": 0.0,
            "packets_get_through_both_routers": after(way_opened(packets, *routers)),
            # Within 2 s. Later there are only signs of life every few seconds.
            "last_data_with_relay": after(max(relayed, default=None)),
            "logged_as_direct": [after(moment) for moment in first("path_changed", "direct")]}


def direct_after(node: Node, other: Node, since: float) -> float | None:
    """Seconds from the first connection to the first direct path, by the log
    of the daemon, which looks once a second."""
    connected = None
    for line in node.about(other, since):
        if line["event"] == "connected" and connected is None:
            connected = line["time_ms"]
        if line.get("path") == "direct" and connected is not None:
            return round((line["time_ms"] - connected) / 1000, 2)
    return None


def p3(lab: Lab) -> None:
    lab.need_pair()
    outcomes = []
    lab.measure("each_time", "after the first, both nodes start again with new keys and new state "
                             "directories, and are paired again; the routers stay as they are")
    for time_number in 1, 2, 3:
        if time_number > 1:
            for number in 1, 2:
                lab.nodes[number].end(signal.SIGTERM)
            for number in 1, 2:
                lab.add_node(number, time_number)
            for number in 1, 2:
                has_relay, _, addresses = lab.await_addresses(lab.nodes[number])
                if not has_relay:
                    raise HarnessError(f"n{number} did not find the relay again: {addresses}")
            lab.paired_at = lab.pair(lab.nodes[1], lab.nodes[2])
            lab.first_messages(lab.nodes[1], lab.nodes[2])
        one, other = lab.nodes[1], lab.nodes[2]
        left = max(1.0, lab.paired_at + 30 - time.time())
        direct = poll(left, lambda: one.path(other) == other.path(one) == "direct", 0.1)
        outcome = {"direct": bool(direct),
                   "seconds_after_pairing": direct_timing(lab, one, other, lab.paired_at),
                   "first_messages": lab.first_way(one, other)}
        lab.check(f"time {time_number}: both sides report a direct path within 30 s", direct,
                  [one.path(other), other.path(one)])
        # What the change of the path left on its way is not counted.
        time.sleep(2)
        outcome |= lab.exchange(one, other, 20, 8000)
        lab.check(f"time {time_number}: the messages went from router to router, not through the relay",
                  outcome["way_by_capture"] == "direct", outcome)
        outcomes.append(outcome)
        lab.measure("outcomes", outcomes)
    count = sum(outcome["direct"] for outcome in outcomes)
    lab.measure("direct_paths", f"{count} of 3")
    lab.measure("kill_criterion_met", count == 0)


def p4(lab: Lab) -> None:
    one, other = lab.need_pair()
    if not (one.path(other) == other.path(one) == "direct"):
        raise NotRun("n1 and n2 have no direct connection that could survive")
    before = [one.peer(other)["since_ms"], other.peer(one)["since_ms"]]
    start = time.time()
    lab.relay.end(signal.SIGKILL)
    # The last packets of the relay are still on their way (the delay).
    time.sleep(1)
    stopped = time.time()
    try:
        lab.check("nothing answers at the address of the relay",
                  not tcp_answers(node_ns(1), RELAY, RELAY_PORT))
        # Longer than 30 s, after which the transport gives a silent path
        # through a relay up.
        found = lab.exchange(one, other, 20, 1000, pause=2.0)
        lab.measure("exchange", found)
        lab.check("messages were exchanged for at least 30 s without the relay",
                  not lab.relay.alive() and found["seconds"] >= 30, found["seconds"])
        lab.check("the messages went from router to router", found["way_by_capture"] == "direct", found)
        after = [one.peer(other).get("since_ms"), other.peer(one).get("since_ms")]
        lab.check("it is still the same connection on both sides", before == after,
                  {"before": before, "after": after})
        lab.check("it is still direct", found["path_by_status"] == ["direct", "direct"],
                  found["path_by_status"])
        lab.measure("daemon_logs", {node.name: node.events(start)[:40] for node in lab.nodes.values()
                                    if node.alive()})
    finally:
        again = lab.relay.start()
    wanted = {node.fingerprint for node in lab.nodes.values()}
    back = poll(60, lambda: wanted <= lab.relay.clients(again))
    lab.measure("all_nodes_back_at_the_relay_after_seconds",
                round(time.time() - again, 1) if back else None)
    end = time.time()
    windows = {"while_it_was_killed": (start, stopped), "while_it_was_stopped": (stopped, again),
               "after_it_was_started_again": (again, end)}
    contact = {}
    for name, (first, last) in windows.items():
        packets = lab.capture.between(first, last)
        contact[name] = {"seconds": round(last - first, 1), **relay_contact(packets), "traffic": pairs(packets)}
    lab.measure("relay_contact", contact)
    silent = contact["while_it_was_stopped"]
    answers = silent["from_relay"]
    lab.check("while the relay was stopped, only refusals of the kernel came from its address, without data",
              set(answers["kinds"]) <= KERNEL_ANSWERS and answers["tcp_payload"] == answers["udp_payload"] == 0,
              answers)
    lab.check("while the relay was stopped, no node could hand it a message (no data over TCP)",
              silent["to_relay"]["tcp_payload"] == 0, silent["to_relay"])


def p5(lab: Lab) -> None:
    one, third = lab.nodes.get(1), lab.nodes.get(3)
    if not (one and third and one.alive() and third.alive()):
        raise NotRun("n1 and n3 do not run")
    paired = lab.pair(one, third)
    # As long as in P3, so that a direct path would have had the same chance.
    poll(paired + 30 - time.time(), lambda: one.path(third) == third.path(one) == "direct")
    time.sleep(2)
    found = lab.exchange(one, third, 20, 8000)
    lab.measure("exchange", found)
    lab.measure("predicted", "relayed")
    lab.measure("as_predicted", found["way_by_capture"] == "relayed")
    lab.check("both sides report the path the capture shows",
              found["path_by_status"] == [found["way_by_capture"]] * 2, found)


def own_nodes(lab: Lab) -> None:
    """n4 becomes a node of the same person as n1. The rule is in the core
    (node.rs, `records_for` and `address_record`): n1 passes the address
    records of its peers on to n4, and n4 keeps only those of nodes it trusts
    itself. So n4 gets no peer that nobody paired it with."""
    one, other = lab.need_pair()
    fourth = lab.nodes.get(4)
    if not (fourth and fourth.alive()):
        raise NotRun("n4 does not run")
    start = time.time()
    lab.pair(one, fourth, "own-node")
    messages = [lab.send(one, fourth), lab.send(fourth, one)]
    lab.check_delivery("a message each way between n1 and n4 arrives exactly once", messages, 20)
    lab.check("n1 has the address record of n2, which it can pass on",
              poll(20, lambda: other.id in one.address_book()))
    lab.check("n4 has the address record of n1", poll(20, lambda: one.id in fourth.address_book()))
    # n1 sends all its records at once; this is long enough for the rest.
    time.sleep(5)
    names = {node.id: node.name for node in lab.nodes.values()}

    def named(ids) -> list[str]:
        return sorted(names.get(one_id, "unknown") for one_id in ids)

    lab.check("n4 kept no address record but that of n1", fourth.address_book() == {one.id},
              named(fourth.address_book()))
    for node in fourth, other:
        trusted = {peer["node"] for peer in node.ask("peers")["peers"]}
        seen = {peer["node"] for peer in node.status()["peers"]}
        lab.check(f"{node.name} knows only n1", trusted == seen == {one.id},
                  {"trusted": named(trusted), "in_status": named(seen)})
    lab.check("n2 did not learn the address of n4", fourth.id not in other.address_book())
    refused = run(fourth.binary, "--control", str(fourth.control), "send", other.id, "-", "--json",
                  text="not to be sent", check=False, environment=clean_environment(fourth.home))
    lab.check("n4 refuses to send n2 a message, because it does not trust it (TUR-NETWORK-PEER-001)",
              refused.returncode != 0 and "TUR-NETWORK-PEER-001" in refused.stderr, refused.stderr[:200])
    met = [packet for packet in lab.capture.between(start, time.time())
           if {packet.source, packet.target} == {outside_address(4), outside_address(2)}]
    lab.check("no packet went between the routers of n4 and n2", not met, pairs(met))
    lab.measure("path_between_n1_and_n4", [one.path(fourth), fourth.path(one)])
    lab.measure("not_shown", "that n1 did send the record of n2: the connection is encrypted, and n4 drops "
                             "it without a line in its log")


def p9(lab: Lab) -> None:
    """n1 publishes a site. n2 fetches it over a direct path and n3 through the
    relay, and a browser at each of them reads it."""
    one, other = lab.need_pair()
    third = lab.nodes.get(3)
    if not (third and third.alive() and one.peer(third).get("link") == "connected"):
        raise NotRun("n1 and n3 are not connected")
    files = {"index.html": b"<h1>across routers</h1>",
             "notes/index.html": b"<p>a page in a directory",
             "picture.png": random.Random(9).randbytes(SITE_BYTES)}
    source = lab.work / "site"
    for name, data in files.items():
        place = source / name
        place.parent.mkdir(parents=True, exist_ok=True)
        place.write_bytes(data)
    size = sum(map(len, files.values()))
    site = one.ask("site", "create", "routers", "--title", "Across routers")["site"]
    published = one.ask("site", "publish", str(source), "--site", "routers", "--wait")
    lab.check("n1 published the site", published["state"] == "done" and published["version"] == 1, published)
    host = f"{site}.localhost:{GATEWAY_PORT}"
    lab.check("n1's gateway serves it", browse(node_ns(1), host, "/")[2] == files["index.html"])
    lab.measure("site", {"files": len(files), "bytes": size})
    for reader in other, third:
        name = reader.name
        status = browse(node_ns(reader.number), host, "/")[0]
        lab.check(f"{name}'s gateway has nothing of the site before", status == 404, status)
        one.ask("peer", "set", reader.id, "--abilities", "connect,message,blob-fetch")
        way = [one.path(reader), reader.path(one)]
        start = time.time()
        fetch = reader.ask("site", "fetch", site, "--from", one.id)["id"]

        def ended():
            found = next((entry for entry in reader.ask("operations")["operations"] if entry["id"] == fetch), {})
            return found if found.get("state") != "running" else None

        found = poll(60, ended, 0.1) or {"state": "still running"}
        end = time.time()
        # What the last packets of it are still on their way.
        time.sleep(1)
        direct, relayed = sent_ways(lab.capture.between(start, end + 1),
                                    {outside_address(1), outside_address(reader.number)})
        result = {"state": found["state"], "code": found.get("code"), "seconds": round(end - start, 2),
                  "payload_between_routers": direct, "payload_with_relay": relayed,
                  "way_by_capture": way_of(direct, relayed, size), "path_by_status_before": way,
                  "path_by_status_after": [one.path(reader), reader.path(one)]}
        lab.measure(name, result)
        if not lab.check(f"{name} fetched the site within 60 s", found["state"] == "done", result):
            continue
        # As in P5: that n3 is relayed is a prediction. If its path were direct,
        # that would be the finding, and the capture would have to say so too.
        expected = "direct" if reader is other or way == ["direct", "direct"] else "relayed"
        lab.check(f"the site went to {name} the way that is expected ({expected})",
                  result["way_by_capture"] == expected, result)
        wrong = []
        for path, data in [("/", files["index.html"]), ("/notes/", files["notes/index.html"]),
                           *((f"/{file}", data) for file, data in files.items())]:
            status, headers, body = browse(node_ns(reader.number), host, path)
            if (status, body) != (200, data) or headers.get("X-Content-Type-Options") != "nosniff":
                wrong.append({"path": path, "status": status, "bytes": len(body)})
        lab.check(f"{name}'s gateway serves every file with the right bytes", not wrong, wrong)
        status, _, body = browse(node_ns(reader.number), f"example.com:{GATEWAY_PORT}", "/")
        lab.check(f"{name}'s gateway serves nothing under another name", status == 421 and
                  files["index.html"] not in body, status)
    slow = {node.name: node.status()["slow_streams"] for node in (one, other, third)}
    lab.check("no stream was given up because of the amount", not any(slow.values()), slow)


def p6(lab: Lab) -> None:
    one, other = lab.need_pair()
    other.end(signal.SIGKILL)
    messages = [lab.send(one, other) for _ in range(3)]
    time.sleep(5)
    began = other.start()
    connected = poll(120, lambda: other.peer(one).get("link") == "connected", 0.25)
    lab.check("n2 is connected again within 120 s, without a command", connected)
    lab.measure("seconds_to_connection", round(time.time() - began, 1) if connected else None)
    lab.check_delivery("the 3 messages sent while it was gone arrive exactly once", messages, 90)
    lab.measure("seconds_to_the_last_message", round(time.time() - began, 1))
    order = [message["id"] for message in other.mailbox() if message["id"] in {sent.id for sent in messages}]
    lab.check("they arrive in their order", order == [sent.id for sent in messages])
    poll(30, lambda: one.path(other) == other.path(one) == "direct")
    lab.measure("path_afterwards", [one.path(other), other.path(one)])
    lab.measure("seconds_to_direct", [direct_after(one, other, began), direct_after(other, one, began)])


def p7(lab: Lab) -> None:
    one, other = lab.need_pair()
    lab.measure("kind", "only measured: nothing is asserted about how fast it is, or whether")
    before = one.peer(other).get("since_ms")
    lab.measure("path_before", [one.path(other), other.path(one)])
    run("ip", "-n", router(2), "addr", "del", f"{outside_address(2)}/24", "dev", "wan")
    run("ip", "-n", router(2), "addr", "add", f"{SECOND_ADDRESS}/24", "dev", "wan")
    within(router(2), "conntrack", "-F")
    moved = time.time()
    messages = [lab.send(one, other), lab.send(other, one)]
    done = lab.arrived(messages, 150)
    lab.measure("seconds_until_messages_arrive_both_ways", round(time.time() - moved, 1) if done else None)
    if done:
        direct = poll(60, lambda: one.path(other) == other.path(one) == "direct")
        lab.measure("seconds_until_direct_again", round(time.time() - moved, 1) if direct else None)
    lab.measure("path_afterwards", [one.path(other), other.path(one)])
    lab.measure("same_connection", one.peer(other).get("since_ms") == before)
    lab.measure("daemon_logs", {node.name: node.events(moved)[:40] for node in (one, other)})


def p8(lab: Lab) -> None:
    if not lab.capture:
        raise NotRun("there is no network")
    # Also what an acknowledgement that was lost would have repeated by now.
    running = [sent for sent in lab.sent if sent.receiver.alive()]
    if running:
        found = lab.delivery(running)
        late = lab.delivery([sent for sent in running if sent.phase == "P7"])["missing"]
        lab.measure("messages_of_the_whole_run", found | {"of_nodes_that_were_replaced": len(lab.sent) - len(running),
                                                          "missing_only_since_P7": late})
        lab.check("no message of the whole run is lost, repeated or altered",
                  found["missing"] == late and not found["repeated"] and not found["altered"], found)
    check_isolation(lab)
    outside = {}
    for number in NUMBERS:
        text = within(router(number), "nft", "list", "counter", "inet", "tur", "outside").stdout
        count = re.search(r"packets (\d+)", text)
        if not count:
            raise HarnessError("the counter of a router cannot be read")
        entry = {"packets": int(count.group(1))}
        if entry["packets"]:
            entry["addresses"] = within(router(number), "nft", "list", "set", "inet", "tur",
                                        "outside_addresses").stdout
        outside[f"n{number}"] = entry
    lab.check("no node tried to reach an address outside the test",
              all(entry["packets"] == 0 for entry in outside.values()), outside)
    ended = lab.capture.stop()
    lab.measure("capture", ended)
    if ended["ended_early"]:
        raise HarnessError("the capture ended before the test, so it proves nothing")
    lab.check("the capture is complete", ended["dropped_by_kernel"] == 0, ended)
    packets = lab.capture.all()
    lab.measure("packets", len(packets))
    # tcpdump throws away what it had not read when it was told to end.
    lab.measure("last_packet_seconds_before_the_end", round(time.time() - packets[-1].time, 1) if packets else None)
    lab.measure("link_local", pairs([packet for packet in packets if classify(packet) == LINK_LOCAL]))
    strangers = pairs([packet for packet in packets if classify(packet) == STRANGER])
    lab.check("every packet on the internet has two ends that belong to the test, "
              "or comes from one and cannot leave the link",
              packets and not strangers, strangers[:20])


# ----- P10: a name changes hands -------------------------------------------

# The name in the owner's brief. No real ledger should offer `.ai`.
NAME = "mycompany.ai"
NAME_HOST = f"{NAME}.localhost:{GATEWAY_PORT}"
# A proposal and the votes for it take two ways of 20 ms each, and a daemon looks
# at the clock four times in an epoch. The rest is for a slow disk.
EPOCH_MS = 1000
COMMIT_SECONDS = 3
FOLLOWERS = (1, 2, 3)
# For how many seconds after the last confirmation the gateway of each still
# answers for a name. n3 is the one that is cut off.
MAX_STALE = {1: 600, 2: 600, 3: 15}
# How long an operation has to stay undecided while two of four witnesses run.
HOLD_SECONDS = 12
FINAL_SECONDS = 60
NOT_JUDGED = "not judged"
STEPS = {
    0: "the witnesses start, and n1, n2 and n3 follow the ledger",
    1: "every follower is confirmed by a quorum",
    2: "Alice registers the name",
    3: "the name shows her site",
    4: "Alice offers the name to Bob, with one witness killed",
    5: "Bob accepts, still with three of four witnesses",
    6: "what Alice signed before and what she signs now is refused",
    7: "the kept site, and then Bob's",
    8: "one history",
    9: "a second witness stops, and both come back",
    10: "n3 is cut off from the witnesses",
    11: "what went over the network, and what is on the disks",
}
CHANGES = ["registered", "target-set", "transfer-started", "transferred", "admin-set", "target-set"]


def change_of(entry: dict) -> tuple[str, dict]:
    """The kind of a step in the history of a name, and what belongs to it."""
    change = entry["change"]
    return next(iter(change.items())) if isinstance(change, dict) else (change, {})


def owner_at(entries: list[dict], height: int) -> tuple[str | None, int | None]:
    """Who owned a name after the block of this height, and in which ownership
    epoch, by its history."""
    owner, epoch = None, None
    for entry in entries:
        if entry["height"] > height:
            break
        kind, what = change_of(entry)
        if kind == "registered":
            owner = what["owner"]["keys"][0]
        elif kind == "transferred":
            owner = what["transfer"]["to"]["keys"][0]
        epoch = entry["epoch"]
    return owner, epoch


def forms_of(seed: str) -> list[bytes]:
    """The forms in which a secret key could have been written down."""
    raw = bytes.fromhex(seed)
    base32 = base64.b32encode(raw).rstrip(b"=")
    return [seed.encode(), seed.upper().encode(), raw, base64.b64encode(raw).rstrip(b"="),
            base64.urlsafe_b64encode(raw).rstrip(b"="), base32, base32.lower()]


def files_with(directory: pathlib.Path, seeds: list[str], leave_out: pathlib.Path | None = None) -> list[str]:
    """The files below a directory in which one of the secret keys is."""
    needles = [form for seed in seeds for form in forms_of(seed)]
    found = []
    for path in sorted(directory.rglob("*")):
        if (leave_out and leave_out in path.parents) or path.is_symlink() or not path.is_file():
            continue
        try:
            data = path.read_bytes()
        except FileNotFoundError:
            # A daemon that runs replaces its files.
            continue
        if any(needle in data for needle in needles):
            found.append(str(path.relative_to(directory)))
    return found


class Owners:
    """The people who own names. Their keys are in one directory, and only the
    program `tur-names` reads them. No daemon is told where it is."""

    def __init__(self, lab: Lab):
        self.binary = str(lab.options.names)
        self.keys = lab.work / "owners"
        self.files = lab.work / "operations"
        self.files.mkdir(mode=0o700)
        self.genesis = self.files / "genesis.json"
        self.public: dict[str, str] = {}
        self.seeds: list[str] = []

    def tool(self, *arguments: str) -> dict:
        done = run(self.binary, *arguments, "--json", environment=clean_environment(self.files))
        try:
            return json.loads(done.stdout)
        except ValueError as error:
            raise HarnessError(f"the answer of tur-names {arguments[0]} is not JSON") from error

    def new_key(self, person: str) -> None:
        file = self.keys / f"{person}.json"
        self.public[person] = self.tool("key", "new", str(file))["key"]
        seed = json.loads(file.read_text())["seed"]
        self.seeds.append(seed)
        OWNER_SECRETS.add(seed)

    def sign(self, person: str, label: str, command: str, *arguments: str,
             node: Node | None = None) -> tuple[pathlib.Path, str]:
        """Makes and signs an operation in a file, for the epoch and version a
        node tells. Returns the file and the identifier."""
        position = []
        if node:
            following = node.ask("names", "show", NAME)["next"]
            if not following:
                raise HarnessError(f"{node.name} does not know {NAME}, so nothing can be signed for it")
            position = ["--epoch", str(following["epoch"]), "--record-version", str(following["version"])]
        file = self.files / f"{label}.json"
        report = self.tool("op", command, "--name", NAME, "--key", str(self.keys / f"{person}.json"),
                           "--genesis", str(self.genesis), "--out", str(file), *position, *arguments)
        return file, report["id"]


class Story:
    """What P10 tells, one method for each step or two."""

    def __init__(self, lab: Lab):
        self.lab = lab
        self.began = time.time()
        self.followers = {number: lab.nodes[number] for number in FOLLOWERS}
        self.witnesses: dict[int, Witness] = {}
        self.owners = Owners(lab)
        self.started: dict[str, float] = {}
        self.steps = [{"step": number, "title": title, "ran": False, "held": None, "seconds": None}
                      for number, title in STEPS.items()]
        self.seconds: dict = {}
        # Every owner a follower ever told: node, height, owner, epoch.
        self.told: set[tuple] = set()
        # Every answer 200 of a gateway under the name: how old what it relied on
        # was at least, in milliseconds, and how old it may be.
        self.served: list[tuple[str, int | None, int]] = []
        # When n2 and n3 began to pair. Before that they have nothing to say to
        # each other.
        self.befriended: float | None = None
        self.current = 0
        lab.measure("steps", self.steps)

    # What is written down.

    @contextlib.contextmanager
    def step(self, number: int):
        """A step has `ran` only if it came to its end, and `held` only if it
        asserted something and all that could be judged was so."""
        entry = self.steps[number]
        self.current = number
        assertions = self.lab.record["assertions"]
        before, began = len(assertions), time.monotonic()
        print(f"  step {number}: {entry['title']}", flush=True)
        try:
            yield
            entry["ran"] = True
        finally:
            judged = [one["held"] for one in assertions[before:] if one["held"] is not None]
            entry["held"] = all(judged) if judged else None
            entry["seconds"] = round(time.monotonic() - began, 1)
            self.lab.save()

    def check(self, name: str, held, measured=None) -> bool:
        return self.lab.check(f"step {self.current}: {name}", bool(held), measured)

    def need(self, name: str, held, measured=None) -> None:
        """An assertion without which the rest of the story means nothing."""
        if not self.check(name, held, measured):
            raise BrokeOff(f"in step {self.current}, not so: {name}")

    def given(self, name: str, held, measured=None) -> None:
        self.lab.given(f"step {self.current}: {name}", held, measured)

    def judge(self, name: str, wrong, measured=None, missing: str = "") -> bool | str:
        """For what is looked at when the story is over, however far it came.
        `wrong` is what was found against TUR, and `missing` says why finding
        nothing means nothing. Returns what is known about it."""
        if wrong or not missing:
            self.check(name, not wrong, measured if measured is not None else wrong)
            return bool(wrong)
        self.lab.not_judged(f"step {self.current}: {name}", missing)
        return NOT_JUDGED

    def measure(self, name: str, seconds: float) -> None:
        self.seconds[name] = round(seconds, 2)
        self.lab.measure("seconds", self.seconds)

    # What the programs are asked.

    def show(self, node: Node) -> dict:
        shown = node.ask("names", "show", NAME)
        owner = shown["owner"]["keys"][0]["key"] if shown["owner"] else None
        epoch = shown["record"]["epoch"] if shown["record"] else None
        self.told.add((node.place, shown["freshness"]["height"], owner, epoch))
        return shown

    def owner(self, node: Node) -> tuple[str | None, int | None]:
        """Whose name it is, and in which ownership epoch, by one node."""
        shown = self.show(node)
        if not shown["record"]:
            return None, None
        owner = shown["owner"]["keys"][0]["key"]
        people = {key: person for person, key in self.owners.public.items()}
        return people.get(owner, owner), shown["record"]["epoch"]

    def target(self, node: Node) -> str | None:
        found = node.ask("names", "resolve", NAME)["target"]
        return found["site"] if found else None

    def standing(self, node: Node) -> dict | None:
        fresh = node.ask("names", "status")["freshness"]
        return fresh if fresh["standing"] == "current" else None

    def page(self, node: Node) -> tuple[int, dict, bytes]:
        """What a browser at a node gets under the name. The clock is read before
        the question, so the daemon looks at it later: an answer 200 whose
        confirmation is older than the limit by this clock is a broken rule and
        not a matter of precision."""
        before = time.time_ns() // 1_000_000
        status, headers, body = browse(node.namespace, NAME_HOST, "/")
        if status == 200:
            as_of = headers.get("TUR-Names-Verified-As-Of", "")
            age = before - int(as_of) if as_of.isdigit() else None
            self.served.append((node.place, age, MAX_STALE[node.number] * 1000))
        return status, headers, body

    # What people do.

    def hand_in(self, node: Node, signed: tuple[pathlib.Path, str]) -> dict:
        submission = node.decision("submit", str(signed[0]))
        if submission["operation"] != signed[1]:
            raise HarnessError("the daemon and tur-names give one operation two identifiers")
        return submission

    def recorded(self, node: Node, signed: tuple[pathlib.Path, str], what: str, since: float) -> None:
        """Waits until an operation is final at a node."""
        def ended():
            submission = node.decision("wait", signed[1], "--timeout", "0")
            return submission if submission["state"] in ("final", "refused") else None

        found = poll(FINAL_SECONDS, ended, 0.1)
        took = time.time() - since
        self.need(f"{what} is final at {node.place} within {FINAL_SECONDS} s", found and found["state"] == "final",
                  found or node.decision("wait", signed[1], "--timeout", "0"))
        self.measure(f"{what}, final at {node.place}", took)

    def all_know(self, what: str, look, since: float | None = None, seconds: float = 20) -> None:
        """Waits until something is so at every follower."""
        waiting, took = list(self.followers.values()), {}
        end = time.monotonic() + seconds
        while waiting:
            for node in list(waiting):
                if look(node):
                    waiting.remove(node)
                    took[node.place] = round(time.time() - since, 2) if since else None
            if time.monotonic() >= end:
                break
            time.sleep(0.1)
        self.need(f"{what} at n1, n2 and n3 within {seconds} s", not waiting,
                  {"not_at": [node.place for node in waiting]} | ({"seconds": took} if since else {}))
        if since:
            for name, value in took.items():
                self.measure(f"{what}, at {name}", value)

    def publish(self, node: Node, label: str, page: bytes) -> str:
        source = self.lab.work / f"site-of-{label}"
        source.mkdir()
        (source / "index.html").write_bytes(page)
        site = node.ask("site", "create", f"of-{label}", "--title", f"Of {label}")["site"]
        published = node.ask("site", "publish", str(source), "--site", f"of-{label}", "--wait")
        self.need(f"{node.place} published the site of {label}", published["state"] == "done", published)
        return site

    def fetch(self, node: Node, source: Node, site: str) -> None:
        source.ask("peer", "set", node.id, "--abilities", "connect,message,blob-fetch")
        fetch = node.ask("site", "fetch", site, "--from", source.id)["id"]

        def ended():
            found = next((entry for entry in node.ask("operations")["operations"] if entry["id"] == fetch), {})
            return found if found.get("state") != "running" else None

        found = poll(30, ended, 0.1) or {"state": "still running"}
        self.need(f"{node.place} fetched the site from {source.place} within 30 s", found["state"] == "done", found)

    def missing(self, node: Node, site: str) -> None:
        status, _, body = self.page(node)
        text = body.decode(errors="replace")
        self.check(f"{node.place} knows what the name shows and does not have it: 404 with the site to fetch",
                   status == 404 and "TUR-NETWORK-NAMES-011" in text and site in text, [status, text[:300]])

    def serves(self, node: Node, site: str, page: bytes, epoch: int, whose: str) -> None:
        found = poll(15, lambda: (answer := self.page(node))[0] == 200 and answer, 0.2) or self.page(node)
        status, headers, body = found
        self.need(f"the gateway of {node.place} serves {whose} under http://{NAME_HOST}/, byte for byte",
                  (status, body) == (200, page), [status, body[:300].decode(errors="replace")])
        lines = {name: headers.get(name) for name in
                 ("TUR-Name", "TUR-Site", "TUR-Name-Epoch", "TUR-Names-Verified-As-Of")}
        self.check(f"with the name, the site, epoch {epoch} and the time of the confirmation in the answer",
                   lines["TUR-Name"] == NAME and lines["TUR-Site"] == site and lines["TUR-Name-Epoch"] == str(epoch)
                   and (lines["TUR-Names-Verified-As-Of"] or "").isdigit(), lines)

    # The story.

    def tell(self) -> None:
        for part in (self.start, self.confirmed, self.register, self.first_site, self.offer, self.accept,
                     self.two_down, self.refused, self.second_site, self.one_history, self.cut_off):
            part()

    def start(self) -> None:
        with self.step(0):
            for number in WITNESS_NUMBERS:
                witness = Witness(self.lab, number)
                self.lab.programs.append(witness)
                self.witnesses[number] = witness
            document = ["genesis", "new", "--suffix", "ai", "--epoch-ms", str(EPOCH_MS),
                        "--min-commit-seconds", str(COMMIT_SECONDS), "--max-commit-hours", "1",
                        "--note", "a test of P10", "--out", str(self.owners.genesis)]
            for witness in self.witnesses.values():
                document += ["--witness", witness.id]
            self.lab.measure("genesis", self.owners.tool(*document))
            shutil.copyfile(self.owners.genesis, self.lab.output / "genesis.json")
            ledger = ["--names-ledger", str(self.owners.genesis)]
            contact = {number: f"{witness.id}@{witness_address(number)}:{LEDGER_PORT}"
                       for number, witness in self.witnesses.items()}

            def contacts(but: int = 0) -> list[str]:
                return [part for number, text in contact.items() if number != but
                        for part in ("--names-contact", text)]

            for number, witness in self.witnesses.items():
                witness.names = [*ledger, "--names-witness", *contacts(number)]
                # Only here: it has never voted. When one is started again, it
                # has to go on with what it has stored.
                witness.ask("names", "witness-init", *ledger, "--state-dir", str(witness.state), "--allow-root")
                witness.start()
            for node in self.followers.values():
                node.end(signal.SIGTERM)
            for number, node in self.followers.items():
                node.names = [*ledger, "--names-max-stale", str(MAX_STALE[number]), *contacts()]
                self.started[node.place] = node.start()
            roles = {node.place: node.ask("names", "status")["role"]
                     for node in (*self.witnesses.values(), *self.followers.values())}
            self.given("four daemons are witnesses and three are followers",
                       roles == {f"w{number}": "witness" for number in WITNESS_NUMBERS}
                       | {f"n{number}": "follower" for number in FOLLOWERS}, roles)

    def confirmed(self) -> None:
        with self.step(1):
            for node in self.followers.values():
                fresh = poll(30, lambda node=node: self.standing(node), 0.1)
                now = time.time()
                self.need(f"a quorum confirmed what {node.place} has, within 30 s", fresh,
                          fresh or node.ask("names", "status"))
                self.measure(f"from the start of {node.place} until it was seen to be confirmed",
                             now - self.started[node.place])
            self.lab.measure("seconds_note", "n1, n2 and n3 are started and then looked at one after the other, "
                                             "so the numbers of step 1 are upper limits")
            # The sites go over these connections, the ledger does not.
            one, second, third = self.followers.values()
            self.need("n1 is connected with n2 and with n3 again within 90 s",
                      poll(90, lambda: connected(one, second) and connected(one, third)),
                      [one.peer(second).get("link"), one.peer(third).get("link")])

    def register(self) -> None:
        with self.step(2):
            for person in "alice", "bob", "helper":
                self.owners.new_key(person)
            one = self.followers[1]
            salt = str(self.owners.files / "salt.txt")
            announced = self.owners.sign("alice", "announce", "register-commit", "--salt-file", salt)
            registration = self.owners.sign("alice", "register", "register", "--salt-file", salt)
            began = time.time()
            states = [self.hand_in(one, announced)["state"], self.hand_in(one, registration)["state"]]
            self.check("n1 passes on the announcement, and keeps the registration to itself for now",
                       states == ["pending", "held"], states)
            self.recorded(one, announced, "the announcement", began)
            self.recorded(one, registration, "the registration", began)
            self.all_know("the name is Alice's", lambda node: self.owner(node) == ("alice", 1), began)

    def first_site(self) -> None:
        with self.step(3):
            one, third = self.followers[1], self.followers[3]
            self.first_page = b"<h1>from Alice</h1>" + random.Random(10).randbytes(5000).hex().encode()
            self.first = self.publish(one, "alice", self.first_page)
            shown = self.owners.sign("alice", "alice-target", "set-target", "--target", self.first, node=one)
            began = time.time()
            self.hand_in(one, shown)
            self.recorded(one, shown, "her target", began)
            self.all_know("the name shows Alice's site", lambda node: self.target(node) == self.first, began)
            self.missing(third, self.first)
            self.fetch(third, one, self.first)
            self.serves(third, self.first, self.first_page, 1, "Alice's site")

    def offer(self) -> None:
        with self.step(4):
            one, second = self.followers[1], self.followers[2]
            # Signed now and kept: clears the target.
            self.kept = self.owners.sign("alice", "alice-before", "set-target", "--none", node=one)
            self.witnesses[4].end(signal.SIGKILL)
            self.given("w4 was killed", not self.witnesses[4].alive())
            bob = self.owners.public["bob"]
            offered = self.owners.sign("alice", "offer", "transfer-start", "--to", bob, "--expires-hours", "1",
                                       node=one)
            began = time.time()
            self.hand_in(one, offered)
            self.recorded(one, offered, "the offer", began)
            offers = poll(20, lambda: second.ask("names", "offers", bob)["offers"], 0.1) or []
            self.need("n2 lists the offer, from Alice's key and to Bob's",
                      len(offers) == 1 and offers[0]["name"] == NAME and offers[0]["transfer"] == offered[1]
                      and [key["key"] for key in offers[0]["to"]["keys"]] == [bob]
                      and [key["key"] for key in offers[0]["from"]["keys"]] == [self.owners.public["alice"]], offers)
            self.measure("the offer, listed at n2", time.time() - began)
            self.offered = offered[1]
            self.all_know("the offer is known", lambda node: self.show(node)["offer"])
            owners = {node.place: self.owner(node) for node in self.followers.values()}
            self.check("all three still say that the name is Alice's",
                       all(owner == ("alice", 1) for owner in owners.values()), owners)

    def accept(self) -> None:
        with self.step(5):
            second = self.followers[2]
            accepted = self.owners.sign("bob", "accept", "transfer-accept", "--transfer", self.offered, node=second)
            began = time.time()
            self.hand_in(second, accepted)
            self.recorded(second, accepted, "the transfer", began)
            self.all_know("the name is Bob's, in epoch 2", lambda node: self.owner(node) == ("bob", 2), began)
            alive = [witness.place for witness in self.witnesses.values() if witness.alive()]
            # One that ended by itself would be a finding.
            self.check("only w1, w2 and w3 ran meanwhile", alive == ["w1", "w2", "w3"], alive)

    def two_down(self) -> None:
        with self.step(9):
            second = self.followers[2]
            helper = self.owners.public["helper"]
            until = str(time.time_ns() // 1_000_000 + 86_400_000)
            waits = self.owners.sign("bob", "helper", "set-admin", "--admin", helper, "--may", "target",
                                     "--until", until, node=second)
            self.witnesses[3].end(signal.SIGTERM)
            alive = [witness.place for witness in self.witnesses.values() if witness.alive()]
            self.given("only w1 and w2 are left", alive == ["w1", "w2"], alive)

            def appointed(node: Node) -> bool:
                record = self.show(node)["record"] or {"admins": []}
                return any(admin["key"] == helper for admin in record["admins"])

            began = time.time()
            states, early = Counter([self.hand_in(second, waits)["state"]]), []
            while time.time() - began < HOLD_SECONDS:
                states[second.decision("wait", waits[1], "--timeout", "0")["state"]] += 1
                early += [node.place for node in self.followers.values() if appointed(node)]
                time.sleep(0.5)
            self.measure("undecided with two of four witnesses", time.time() - began)
            self.need(f"with two of four witnesses the operation stays undecided for {HOLD_SECONDS} s",
                      set(states) == {"pending"} and states["pending"] >= 5, dict(states))
            self.check("meanwhile no follower reports it", not early, dict(Counter(early)))
            back = self.witnesses[3].start()
            self.recorded(second, waits, "what waited, from the start of w3", back)
            self.all_know("what waited is known", appointed, back)
            back = self.witnesses[4].start()
            role = self.witnesses[4].ask("names", "status")["witness"]
            self.check("w4 has kept its votes when it was killed, so it is not silent",
                       role["running"] and role["silent_until"] is None, role)

            def heights() -> dict:
                return {witness.place: witness.ask("names", "status")["freshness"]["height"]
                        for witness in self.witnesses.values()}

            same = poll(FINAL_SECONDS, lambda: len(set(heights().values())) == 1, 0.2)
            self.need(f"w4 has the same final height as the others within {FINAL_SECONDS} s", same, heights())
            self.measure("w4 caught up, from its start", time.time() - back)
            roles = {witness.place: witness.ask("names", "status")["witness"] for witness in self.witnesses.values()}
            self.check("all four vote again, and none saw another contradict itself",
                       all(role["running"] and role["silent_until"] is None and role["evidence"] == 0
                           for role in roles.values()), roles)
            self.all_know("a quorum confirms again", self.standing, back, 60)

    def refused(self) -> None:
        with self.step(6):
            one = self.followers[1]
            before = self.show(one)["record"]
            late = self.owners.sign("alice", "alice-after", "set-target", "--none", node=one)
            codes = {}
            for what, signed, code in (("before the transfer", self.kept, "TUR-NAMES-OP-003"),
                                       ("after it", late, "TUR-NAMES-OWNER-003")):
                self.hand_in(one, signed)
                found = poll(15, lambda signed=signed: (now := one.decision("wait", signed[1], "--timeout", "0"))
                             ["state"] in ("final", "refused") and now, 0.1) or {}
                codes[what] = found.get("code")
                self.check(f"what Alice signed {what} is refused with {code}",
                           found.get("state") == "refused" and found.get("code") == code, found)
            self.lab.measure("codes_of_the_refusals", codes)
            self.lab.measure("refused_by", "n1 itself, from the final blocks it has: it does not hand such an "
                                           "operation to a witness")
            after = {node.place: self.show(node)["record"] == before for node in self.followers.values()}
            self.check("the record of the name is unchanged, and the same at all three", all(after.values()), after)

    def second_site(self) -> None:
        with self.step(7):
            second, third = self.followers[2], self.followers[3]
            self.serves(third, self.first, self.first_page, 2, "the kept site of Alice")
            self.second_page = b"<h1>from Bob</h1>" + random.Random(11).randbytes(5000).hex().encode()
            self.second = self.publish(second, "bob", self.second_page)
            self.befriended = time.time()
            self.lab.pair(second, third)
            shown = self.owners.sign("bob", "bob-target", "set-target", "--target", self.second, node=second)
            began = time.time()
            self.hand_in(second, shown)
            self.recorded(second, shown, "his target", began)
            self.all_know("the name shows Bob's site", lambda node: self.target(node) == self.second, began)
            self.missing(third, self.second)
            self.fetch(third, second, self.second)
            self.serves(third, self.second, self.second_page, 2, "Bob's site")

    def one_history(self) -> None:
        with self.step(8):
            self.all_know(f"{len(CHANGES)} steps are in the history",
                          lambda node: node.ask("names", "history", NAME)["count"] == len(CHANGES))
            histories = {node.place: node.ask("names", "history", NAME)["entries"]
                         for node in self.followers.values()}
            self.check("the history is the same at n1, n2 and n3",
                       histories["n1"] == histories["n2"] == histories["n3"],
                       {name: [entry["operation"] for entry in entries] for name, entries in histories.items()})
            kinds = [change_of(entry)[0] for entry in histories["n1"]]
            self.check("it has the steps of this story in their order", kinds == CHANGES, kinds)
            self.lab.measure("history", histories["n1"])

    def cut_off(self) -> None:
        with self.step(10):
            third, limit = self.followers[3], MAX_STALE[3]
            self.serves(third, self.second, self.second_page, 2, "Bob's site, before the cut")
            within(router(3), "nft", "-f", "-", text=cut_off_rules())
            began = time.time()
            # What was on its way has arrived after this.
            time.sleep(2)
            stands = third.ask("names", "resolve", NAME)["freshness"]["verified_as_of"]
            statuses, wrong = [], []

            def refusal() -> bytes | None:
                found = third.ask("names", "resolve", NAME)
                if (found["freshness"]["verified_as_of"] != stands
                        or (found["target"] or {}).get("site") != self.second):
                    wrong.append(found)
                status, _, body = self.page(third)
                statuses.append((round(time.time() - began, 1), status))
                return body if status == 503 else None

            stale = poll(limit + 20, refusal, 0.25)
            took = time.time() - began
            again = third.ask("names", "resolve", NAME)
            own = browse(third.namespace, f"{self.second}.localhost:{GATEWAY_PORT}", "/")
            count = re.search(r"packets (\d+)", within(router(3), "nft", "list", "counter", "inet", "cutoff",
                                                       "withheld").stdout)
            self.mend()
            mended = time.time()
            self.lab.measure("cut_off", {"statuses": statuses, "limit_seconds": limit, "last_answer": again,
                                         "packets_withheld": int(count.group(1)) if count else None})
            self.given("the router of n3 withheld packets to or from the witnesses", count and int(count.group(1)))
            self.need("names resolve goes on answering with Bob's site, as of a time that stands still",
                      stands and not wrong and again["freshness"]["verified_as_of"] == stands, wrong[:3])
            self.need(f"the gateway of n3 refuses the name with 503 within {limit + 20} s", stale, statuses[-5:])
            self.measure("from the cut until the gateway refuses the name", took)
            self.check("it says why (TUR-NETWORK-NAMES-009) and sends nothing of the site",
                       b"TUR-NETWORK-NAMES-009" in stale and b"from Bob" not in stale,
                       stale[:300].decode(errors="replace"))
            self.check("until then it served the name", all(status == 200 for _, status in statuses[:-1]), statuses)
            self.check("under its own identifier the site was still served then",
                       (own[0], own[2]) == (200, self.second_page), own[0])
            well = poll(60, lambda: self.standing(third) and self.page(third)[0] == 200, 0.2)
            self.need("n3 is confirmed and serves the name again within 60 s", well, third.ask("names", "status"))
            self.measure("from the end of the cut until n3 is well again", time.time() - mended)

    def mend(self) -> None:
        """Ends the cut, if there is one."""
        within(router(3), "nft", "delete", "table", "inet", "cutoff", check=False)

    # What is looked at when the story is over, also if it broke off.

    def describe(self) -> None:
        """How every daemon was when the story broke off."""
        found = {}
        for node in (*self.witnesses.values(), *self.followers.values()):
            if node.alive():
                found[node.place] = {"names": node.ask("names", "status", check=False),
                                    "tracked": node.ask("names", "tracked", check=False)}
            else:
                found[node.place] = "not running"
        self.lab.measure("status_when_it_broke_off", found)

    def facts(self) -> None:
        with self.step(11):
            end = time.time()
            packets = [packet for packet in self.lab.capture.between(self.began, end) if packet.protocol != "arp"]
            # What the kernel says about multicast stays on the link and is not of
            # the ledger. P8 lists it.
            ledger = [packet for packet in packets if {packet.source, packet.target} & WITNESSES.keys()
                      and classify(packet) != LINK_LOCAL]
            homes = {outside_address(number): f"n{number}" for number in FOLLOWERS}
            strange = pairs([packet for packet in ledger
                             if not {packet.source, packet.target} <= WITNESSES.keys() | homes.keys()])
            stranger = self.judge("the witnesses exchanged packets with each other and with the routers of n1, n2 "
                                  "and n3, and with nobody else", strange,
                                  missing="" if ledger else "no packet of a witness was captured")
            size: Counter = Counter()
            for packet in ledger:
                size[packet.source, packet.target] += packet.length
            amounts = {}
            for address, name in WITNESSES.items():
                amounts[name] = {"from_followers": sum(size[home, address] for home in homes),
                                 "to_followers": sum(size[address, home] for home in homes),
                                 "to_other_witnesses": sum(size[address, other] for other in WITNESSES)}
            self.lab.measure("bytes_of_each_witness", amounts)
            self.lab.measure("bytes_between", {f"{homes[home]} and {name}": [size[home, address], size[address, home]]
                                               for home in homes for address, name in WITNESSES.items()})
            silent = [f"{homes[home]} and {name}" for home in homes for address, name in WITNESSES.items()
                      if not (size[home, address] and size[address, home])]
            # Before step 1 is over they may not have come to it.
            early = "" if self.steps[1]["ran"] else "the story broke off before every follower was confirmed"
            if early:
                self.lab.not_judged("step 11: every follower exchanged packets with every witness", early)
            else:
                self.check("every follower exchanged packets with every witness", not silent, silent)
            # n1 has other business with n2 and n3, and nobody can tell what is
            # in a packet. But n2 and n3 had none before they paired.
            strangers = {outside_address(2), outside_address(3)}
            met = pairs([packet for packet in packets if {packet.source, packet.target} == strangers
                         and packet.time < (self.befriended or end)])
            self.judge("no packet went between the routers of n2 and n3 before those two were paired, "
                       "though both followed the ledger", met, missing=early)
            known = {witness.fingerprint for witness in self.witnesses.values()}
            links = {node.place: [line for line in node.events(self.began) if line["event"] == "names_connected"]
                     for node in self.followers.values()}
            foreign = [line for lines in links.values() for line in lines
                       if not (line["peer"] in known and line["dialled_here"])]
            self.judge("by its log, each follower dialled only witnesses for the ledger, and nobody dialled it",
                       foreign, foreign or {place: len(lines) for place, lines in links.items()},
                       "" if all(links.values()) else "a follower has no line about a connection for the ledger")

            false, missing = [], "no follower told an owner"
            self.lab.measure("different_answers_about_the_owner", len(self.told))
            if any(owner for _, _, owner, _ in self.told):
                witness = next((one for one in self.witnesses.values() if one.alive()), None)
                history = witness and witness.ask("names", "history", NAME, check=False)
                missing = "" if history else "no witness tells the history"
                if history:
                    false = sorted(str(one) for one in self.told if owner_at(history["entries"], one[1]) != one[2:])
            false = self.judge("no follower ever told an owner that was not the final one at the height it told",
                               false, missing=missing)
            ages = [age for _, age, _ in self.served]
            old = [one for one in self.served if one[1] is not None and one[1] > one[2]]
            self.lab.measure("answers_of_a_gateway_under_the_name", {
                "count": len(ages), "without_a_time": ages.count(None),
                "oldest_confirmation_ms": {place: max((age for where, age, _ in self.served
                                                       if where == place and age is not None), default=None)
                                           for place in ("n1", "n2", "n3")}})
            old = self.judge("no gateway served the name on a confirmation older than its limit", old, old[:5],
                             "no gateway served the name" if not ages
                             else "an answer had no time in it" if None in ages else "")

            keys, seeds = self.owners.keys, self.owners.seeds
            # A search that finds nothing means something only if it can find.
            able = len(files_with(keys, seeds)) == len(seeds)
            leaked = files_with(self.lab.work, seeds, keys) + files_with(self.lab.output, seeds)
            leaked = self.judge("no secret key of an owner is outside the directory for them: in no state directory, "
                                "no operation and no log", leaked,
                                missing="there were no keys yet" if not seeds
                                else "" if able else "the search does not even find them where they belong")
            self.lab.measure("kill_criteria_met", {
                "an owner that was never final": false,
                "a name served beyond the limit": old,
                "a secret key outside its directory": leaked,
                "a packet of the ledger to somebody else": stranger})
            self.given("the search for the secret keys of the owners finds them where they belong", able)


def connected(one: Node, other: Node) -> bool:
    return all(side.get("link") == "connected" for side in (one.peer(other), other.peer(one)))


def names(lab: Lab) -> None:
    """Alice registers a name, it shows her site, and it becomes Bob's. The
    people, the witnesses and the reader have a daemon each."""
    one, second = lab.need_pair()
    third = lab.nodes.get(3)
    if not (third and third.alive() and connected(one, third)):
        raise NotRun("n1 and n3 are not connected")
    story = lab.story = Story(lab)
    trouble: Exception | None = None
    try:
        story.tell()
    except Exception as error:
        trouble = error
    # What must never happen is looked for also if the story broke off.
    try:
        if trouble:
            story.mend()
            story.describe()
        story.facts()
    finally:
        if trouble:
            raise trouble
    behind = [entry["step"] for entry in story.steps if not entry["ran"]]
    if behind:
        raise HarnessError(f"steps that did not run: {behind}")
    open_questions = [entry["name"] for entry in lab.record["assertions"] if entry["held"] is None]
    if open_questions:
        raise HarnessError(f"the story came to its end, and this could not be judged: {open_questions}")


def names_over(lab: Lab) -> None:
    """Puts back what P9 left: n1, n2 and n3 without a ledger, n1 connected with
    both others, n2 and n3 strangers. A phase of its own, so that it is done also
    if P10 used up its time."""
    story = lab.story
    if not story:
        raise NotRun("P10 changed nothing")
    story.mend()
    one, second, third = story.followers.values()
    if story.befriended:
        for node, other in (second, third), (third, second):
            if node.alive():
                node.ask("revoke", other.id, check=False)
    for program in (*story.followers.values(), *story.witnesses.values()):
        program.end(signal.SIGTERM)
    began = time.time()
    for node in story.followers.values():
        node.names = []
        node.start()
    back = poll(90, lambda: connected(one, second) and connected(one, third), 0.25)
    lab.check("n1 is connected with n2 and with n3 again within 90 s", back,
              [one.peer(second).get("link"), one.peer(third).get("link")])
    lab.measure("seconds_to_connection", round(time.time() - began, 1) if back else None)
    lab.check("n2 and n3 do not trust each other and are not connected",
              not (second.trusts(third) or third.trusts(second) or second.peer(third) or third.peer(second)))
    answer = run(one.binary, "--control", str(one.control), "names", "status", "--json", check=False,
                 environment=clean_environment(one.home))
    lab.check("n1 follows no ledger any more (TUR-NETWORK-NAMES-001)",
              answer.returncode != 0 and "TUR-NETWORK-NAMES-001" in answer.stderr, answer.stderr[:200])
    poll(30, lambda: one.path(second) == second.path(one) == "direct")
    lab.measure("path_afterwards", {"n1 and n2": [one.path(second), second.path(one)],
                                    "n1 and n3": [one.path(third), third.path(one)]})
    quiet = time.time()
    time.sleep(5)
    late = pairs([packet for packet in lab.capture.between(quiet, quiet + 5)
                  if packet.protocol != "arp" and {packet.source, packet.target} & WITNESSES.keys()])
    lab.check("no packet goes to or from an address of a witness for 5 s", not late, late)


# ----- Phases --------------------------------------------------------------

# In the order they run. P9 is before P6 because n1 and n2 have a direct path
# then, and before P7 because r2 has another address after that. P10 comes after
# P9 and before P6 for the same reasons. It starts n1, n2 and n3 as followers of
# a ledger, and P10b starts them without it again, so that P6, P7 and P8 are
# about the same daemons as without P10.
# Name, what it is, its limit in seconds, and what it does.
PHASES = [
    ("P0", "the network", 90, p0),
    ("P1", "start", 120, p1),
    ("P2", "pair n1 and n2", 70, p2),
    ("P2b", "a pairing that is rejected", 130, rejected),
    ("P3", "direct path, three times", 270, p3),
    ("P4", "loss of the relay", 170, p4),
    ("P5", "a router that randomises ports", 130, p5),
    ("P5b", "own nodes", 110, own_nodes),
    ("P9", "a site across routers", 170, p9),
    ("P10", "a name changes hands", 480, names),
    ("P10b", "the same nodes without names again", 180, names_over),
    ("P6", "restart of a node", 270, p6),
    ("P7", "another address outside (optional)", 270, p7),
    ("P8", "silence", 90, p8),
]
NAMES_PHASES = ("P10", "P10b")
# How long the last phase needs. The others leave it that much.
RESERVE = 60

HELD, FAILED, HARNESS_ERROR, NOT_RUN = "assertions held", "assertion failed", "harness error", "not run"


def on_alarm(_number, _frame):
    raise PhaseTimeout


def on_terminate(_number, _frame):
    raise SystemExit("terminated from outside")


def run_phase(lab: Lab, name: str, title: str, limit: int, work) -> None:
    lab.phase = name
    lab.record = {"phase": name, "title": title, "status": "running", "outcome": None,
                  "start": round(time.time(), 3), "end": None, "assertions": [], "measurements": {}}
    lab.results["phases"].append(lab.record)
    lab.save()
    print(f"{name} {title}", flush=True)
    record = lab.record
    left = lab.left() - (0 if name == "P8" else RESERVE)
    try:
        if left < 10:
            raise NotRun("the time for the whole test is used up")
        signal.setitimer(signal.ITIMER_REAL, min(limit, left))
        try:
            work(lab)
        finally:
            signal.setitimer(signal.ITIMER_REAL, 0)
        record["status"] = "ran"
        held = all(entry["held"] is not False for entry in record["assertions"])
        record["outcome"] = HELD if held else FAILED
    except NotRun as reason:
        record["status"] = f"{'broke off' if isinstance(reason, BrokeOff) else 'not run'}: {reason}"
        # That two nodes did not pair is a result as well.
        failed = any(entry["held"] is False for entry in record["assertions"])
        record["outcome"] = FAILED if failed else NOT_RUN
    except (Exception, PhaseTimeout) as error:
        record["status"] = "failed"
        record["outcome"] = HARNESS_ERROR
        text = "the phase used up its time" if isinstance(error, PhaseTimeout) else str(error)
        record["error"] = redact(f"{type(error).__name__}: {text}")
        record["where"] = redact("".join(traceback.format_tb(error.__traceback__)[-4:]))
        print(f"  HARNESS ERROR {record['error']}", flush=True)
    record["end"] = round(time.time(), 3)
    try:
        if lab.capture:
            lab.evidence()
            record["traffic"] = pairs([packet for packet in lab.capture.all()
                                       if record["start"] <= packet.time <= record["end"]])
    except (HarnessError, OSError) as error:
        record["evidence_error"] = redact(str(error))
    print(f"  {record['status']}; {record['outcome']}", flush=True)
    lab.save()


def verdict(results: dict) -> tuple[int, str]:
    """The exit code for these results, and why."""
    phases = {record["phase"]: record for record in results.get("phases", [])}
    selected = results.get("selected") or []
    if not selected:
        return 2, "harness error: no phase was selected"
    outcomes = {name: phases.get(name, {}).get("outcome") for name in selected}
    # One that is still running was ended from outside.
    broken = [name for name, outcome in outcomes.items()
              if outcome == HARNESS_ERROR or phases.get(name, {}).get("status") == "running"]
    failed = [name for name, outcome in outcomes.items() if outcome == FAILED]
    absent = [name for name in selected if phases.get(name, {}).get("status") != "ran"
              and name not in broken and name not in failed]
    # A phase that ran without an assertion has to be one that only measures.
    empty = [name for name in selected if outcomes[name] == HELD
             and all(entry["held"] is None for entry in phases[name]["assertions"]) and name != "P7"]
    # What failed before or after the test broke is not hidden by that.
    also = [name for name in broken if any(entry["held"] is False and not entry.get("setup")
                                           for entry in phases.get(name, {}).get("assertions", []))]
    if results.get("secret_found"):
        return 2, "harness error: a ticket or the key of an owner was in the evidence (it was removed)"
    if broken or empty:
        text = (f"harness error in {', '.join(broken + empty)}: the test broke there, which is no result "
                "for or against the hypothesis")
        if failed or also:
            text += f"; apart from that an assertion failed in {', '.join(failed + also)}, which has to be looked at"
        return 2, text
    if failed:
        return 1, f"assertion failed in {', '.join(failed)}: a result against the hypothesis"
    if absent:
        return 3, f"did not run: {', '.join(absent)}: nothing is known about that"
    return 0, "every selected phase ran and every assertion held"


def cell(value) -> str:
    text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)
    return text.replace("|", "\\|").replace("\n", " ")[:300]


def summary(results: dict) -> str:
    """A table for people."""
    shown = {
        "P1": ["addresses"], "P2": ["path_by_status"], "P3": ["direct_paths", "kill_criterion_met"],
        "P4": ["all_nodes_back_at_the_relay_after_seconds"], "P5": ["predicted", "as_predicted"],
        "P6": ["seconds_to_connection", "seconds_to_the_last_message", "path_afterwards"],
        "P7": ["seconds_until_messages_arrive_both_ways", "seconds_until_direct_again", "path_afterwards"],
        "P2b": ["codes_of_the_failures"], "P5b": ["path_between_n1_and_n4"], "P9": ["site", "n2", "n3"], "P8": ["packets", "capture", "link_local"],
        "P10": ["seconds", "kill_criteria_met", "bytes_of_each_witness"],
        "P10b": ["seconds_to_connection", "path_afterwards"],
    }
    lines = ["| Phase | Status | Outcome | Numbers |", "|---|---|---|---|"]
    details = []
    for record in results.get("phases", []):
        measured = record["measurements"]
        numbers = [f"{key}: {cell(measured[key])}" for key in shown.get(record["phase"], []) if key in measured]
        for outcome in measured.get("outcomes", []):
            numbers.append(f"seconds after pairing {cell(outcome['seconds_after_pairing'])}, "
                           f"way by capture {outcome['way_by_capture']}")
        if "exchange" in measured:
            numbers.append(f"way by capture {measured['exchange']['way_by_capture']}")
        lines.append(f"| {record['phase']} {record['title']} | {cell(record['status'])} "
                     f"| {record['outcome']} | {'<br>'.join(numbers)} |")
        for step in measured.get("steps", []):
            if not (step["ran"] and step["held"]):
                details.append(f"- {record['phase']}, step {step['step']} ({step['title']}): "
                               + ("ran to its end" if step["ran"] else "**did not get to its end**"
                                  if step["seconds"] is not None else "not begun"))
        for entry in record["assertions"]:
            if entry["held"]:
                continue
            what = ("" if entry["held"] is None else "**the test did not set this up**: " if entry.get("setup")
                    else "**assertion failed**: ")
            details.append(f"- {record['phase']}: {what}{entry['name']}: {cell(entry['measured'])}")
        if record.get("error"):
            details.append(f"- {record['phase']}: **harness error**: {cell(record['error'])}")
    code, reason = verdict(results)
    lines += ["", *details, "", f"Verdict: {reason} (exit code {code}).", "",
              f"Delay: {results.get('environment', {}).get('delay', 'unknown')}. "
              f"Evidence: {results.get('evidence')}."]
    return "\n".join(lines) + "\n"


def remove_secrets(directory: pathlib.Path) -> bool:
    """No ticket and no key of an owner may be in what is published. Returns
    whether one was."""
    found = False
    for path in directory.rglob("*"):
        if path.is_file() and path.suffix != ".pcap":
            text = path.read_text(errors="replace")
            clean = redact(text)
            if clean != text:
                found = True
                path.write_text(clean)
    return found


def experiment(options: argparse.Namespace) -> int:
    if os.geteuid() != 0:
        print("This needs root.", file=sys.stderr)
        return 2
    os.umask(0o022)
    signal.signal(signal.SIGALRM, on_alarm)
    signal.signal(signal.SIGTERM, on_terminate)
    lab = Lab(options)
    try:
        for name, title, limit, work in PHASES:
            if name in options.phases:
                run_phase(lab, name, title, limit, work)
    finally:
        lab.remove()
        lab.results["secret_found"] = remove_secrets(lab.output)
        lab.save()
        (lab.output / "summary.md").write_text(redact(summary(lab.results)))
    code, reason = verdict(lab.results)
    print(reason, flush=True)
    return code


# ----- Checks of this file -------------------------------------------------


def self_test() -> int:
    """What can be checked without a network, so that a mistake costs seconds
    and not the time to compile the programs."""
    def raw(address: str) -> bytes:
        return bytes(int(part) for part in address.split("."))

    def ip_frame(source: str, target: str, protocol: int, inside: bytes = bytes(20)) -> bytes:
        header = (b"\x45\x00" + struct.pack("!H", 20 + len(inside)) + bytes(5) + bytes([protocol])
                  + bytes(2) + raw(source) + raw(target))
        return bytes(12) + b"\x08\x00" + header + inside

    def tcp(flags: int, data: int = 0) -> bytes:
        return bytes(12) + bytes([0x50, flags]) + bytes(6 + data)

    def one_packet(frame: bytes) -> Packet:
        return parse_frame(0, frame, len(frame))

    def arp_frame(source: str, target: str) -> bytes:
        return bytes(12) + b"\x08\x06" + bytes(14) + raw(source) + bytes(6) + raw(target)

    frames = [ip_frame("203.0.113.1", "203.0.113.2", 17), ip_frame(RELAY, "203.0.113.3", 6),
              arp_frame("203.0.113.1", RELAY), arp_frame("203.0.113.1", "203.0.113.53"),
              ip_frame("203.0.113.1", "192.0.2.1", 17), bytes(12) + b"\x86\xdd" + bytes(40)]
    file = struct.pack("<IHHiIII", 0xA1B2C3D4, 2, 4, 0, 0, SNAP, 1)
    for number, frame in enumerate(frames):
        file += struct.pack("<IIII", 100 + number, 500_000, len(frame), 1000) + frame
    packets = parse_capture(file + b"\x00" * 7)
    assert packets == parse_capture(file)
    assert packets[0] == Packet(100.5, "udp", "203.0.113.1", "203.0.113.2", 1000, 12, "udp"), packets[0]
    assert [classify(packet) for packet in packets] == [
        DIRECT, RELAY_CONTACT, HARNESS, STRANGER, STRANGER, STRANGER]
    assert packets[2].protocol == "arp" and packets[5].protocol == "ethernet-86dd"
    assert len(parse_capture(file[:-1])) == len(frames) - 1
    assert pairs(packets[:1] * 2) == [{"class": DIRECT, "protocol": "udp", "from": "203.0.113.1",
                                       "to": "203.0.113.2", "packets": 2, "bytes": 2000}]

    # The packet that made P8 fail in run 51225103517, byte for byte.
    announcement = bytes.fromhex("2200f9930000000104000000e000006a")
    assert classify(one_packet(ip_frame("203.0.113.100", "224.0.0.22", 2, announcement))) == LINK_LOCAL
    assert classify(one_packet(ip_frame("203.0.113.1", "255.255.255.255", 17))) == LINK_LOCAL
    assert classify(one_packet(ip_frame("203.0.113.1", "203.0.113.255", 17))) == LINK_LOCAL
    for source, target in [("203.0.113.53", "224.0.0.22"), ("0.0.0.0", "255.255.255.255"),
                           ("203.0.113.100", "224.0.1.1"), ("203.0.113.100", "192.0.2.1"),
                           ("192.0.2.1", "203.0.113.100"), ("192.168.1.10", "203.0.113.2")]:
        assert classify(one_packet(ip_frame(source, target, 17))) == STRANGER, (source, target)
    assert classify(one_packet(ip_frame("203.0.113.1", HOST_B, 17))) == HARNESS

    refusals = [one_packet(ip_frame(RELAY, "203.0.113.1", 6, tcp(0x14))),
                one_packet(ip_frame(RELAY, "203.0.113.1", 1, b"\x03\x03" + bytes(40)))]
    attempts = [one_packet(ip_frame("203.0.113.1", RELAY, 6, tcp(0x02))),
                one_packet(ip_frame("203.0.113.1", RELAY, 17, bytes(1208)))]
    found = relay_contact(refusals + attempts)
    assert found["from_relay"]["kinds"] == {"tcp rst+ack": 1, "icmp 3/3": 1}, found
    assert set(found["from_relay"]["kinds"]) <= KERNEL_ANSWERS
    assert found["from_relay"]["tcp_payload"] == found["to_relay"]["tcp_payload"] == 0
    assert found["to_relay"]["udp_payload"] == 1200
    data = one_packet(ip_frame(RELAY, "203.0.113.1", 6, tcp(0x18, 500)))
    assert data.payload == 500 and data.note not in KERNEL_ANSWERS
    ends = "203.0.113.1", "203.0.113.2"
    assert sent_ways([data, *attempts, packets[0]], set(ends)) == (12, 500)

    def moment(when: float, source: str, target: str) -> Packet:
        return Packet(when, "udp", source, target, 60, 20, "udp")

    there, back = ends, ends[::-1]
    assert way_opened([moment(1, *there), moment(2, *there)], *ends) is None
    assert way_opened([moment(1, *there), moment(2, *back)], *ends) is None
    assert way_opened([moment(1, *there), moment(2, *back), moment(3, *there)], *ends) == 3

    assert way_of(1100, 100, 1000) == "direct"
    assert way_of(100, 2200, 1000) == "relayed"
    assert way_of(1100, 2200, 1000) == way_of(0, 0, 1000) == "mixed"

    assert redact('{"ticket": "tur-pair:abc.DEF-_1", "x": 1}') == '{"ticket": "tur-pair:REDACTED", "x": 1}'
    assert "masquerade random" in ruleset(3) and "random" not in ruleset(1)
    assert ruleset(1).count("{") == ruleset(1).count("}")
    names = [name for name, *_ in PHASES]
    assert names[-1] == "P8" and len(set(names)) == len(names)
    assert names.index("P5") < names.index("P9") < names.index("P6") < names.index("P7")
    at = names.index("P9") + 1
    assert tuple(names[at:at + 2]) == NAMES_PHASES and names[at + 2] == "P6"
    self_test_of_names(one_packet, ip_frame)

    def record(name: str, status: str, outcome: str | None, held: bool | None = True) -> dict:
        return {"phase": name, "title": "", "status": status, "outcome": outcome, "measurements": {},
                "assertions": [{"name": "a", "held": held, "measured": None}]}

    good = record("P0", "ran", HELD)
    for others, code in [([], 3), ([record("P1", "ran", HELD)], 0),
                         ([record("P1", "ran", FAILED, False)], 1),
                         ([record("P1", "failed", HARNESS_ERROR)], 2),
                         ([record("P1", "failed", HARNESS_ERROR, False)], 2),
                         ([record("P1", "broke off: x", FAILED, False)], 1),
                         ([record("P1", "ran", HELD, None)], 2),
                         ([record("P1", "running", None)], 2),
                         ([record("P1", "not run: x", NOT_RUN)], 3),
                         ([record("P1", "ran", HELD) | {"assertions": []}], 2)]:
        results = {"selected": ["P0", "P1"], "phases": [good, *others]}
        assert verdict(results)[0] == code, (others, verdict(results))
        assert "Verdict" in summary(results)
    assert verdict({})[0] == 2

    with tempfile.TemporaryDirectory() as directory:
        place = pathlib.Path(directory)
        (place / "a.log").write_text('{"event":"x","time_ms":5}\nno JSON\n')
        assert json_lines(place / "a.log") == [{"event": "x", "time_ms": 5}]
        assert not remove_secrets(place)
        (place / "b.log").write_text("tur-pair:secret and more")
        assert remove_secrets(place)
        assert (place / "b.log").read_text() == "tur-pair:REDACTED and more"
        assert not remove_secrets(place)
        OWNER_SECRETS.add("5ec7e7" * 10 + "0000")
        try:
            (place / "c.log").write_text(f'{{"seed":"{next(iter(OWNER_SECRETS))}"}}')
            assert remove_secrets(place)
            assert (place / "c.log").read_text() == '{"seed":"OWNER-KEY-REDACTED"}'
            assert not remove_secrets(place)
        finally:
            OWNER_SECRETS.clear()
    assert poll(0, lambda: 3) == 3 and poll(0, lambda: 0) is None
    print("self-test: all checks held")
    return 0


def self_test_of_names(one_packet, ip_frame) -> None:
    """The parts of P10 that need no network."""
    def between(source: str, target: str) -> str:
        return classify(one_packet(ip_frame(source, target, 17)))

    assert list(WITNESSES) == [witness_address(number) for number in WITNESS_NUMBERS]
    assert len(TEST_ADDRESSES) == 3 + len(ROUTERS) + len(WITNESSES)
    assert len(set(NAMESPACES)) == len(NAMESPACES) and set(map(witness_ns, WITNESS_NUMBERS)) <= set(NAMESPACES)
    first, other = witness_address(1), witness_address(2)
    assert between("203.0.113.3", first) == between(first, "203.0.113.3") == LEDGER
    assert between(first, other) == AMONG_WITNESSES
    assert between(RELAY, first) == between(first, RELAY) == WITNESS_RELAY
    assert between(HOST_A, first) == HARNESS and between(first, "224.0.0.22") == LINK_LOCAL
    assert between("203.0.113.15", first) == between(first, "192.168.1.10") == STRANGER
    rules = cut_off_rules()
    assert rules.count("{") == rules.count("}") and rules.count("203.0.113.") == 2 * len(WITNESSES)

    def entry(height: int, epoch: int, change) -> dict:
        return {"height": height, "epoch": epoch, "change": change}

    history = [entry(3, 1, {"registered": {"owner": {"keys": ["alice"], "threshold": 1}, "target": None}}),
               entry(5, 1, {"target-set": {"before": None, "after": None}}),
               entry(8, 2, {"transferred": {"transfer": {"to": {"keys": ["bob"], "threshold": 1}}}}),
               entry(9, 2, "removed")]
    assert [owner_at(history, height) for height in (2, 3, 7, 8, 20)] == [
        (None, None), ("alice", 1), ("alice", 1), ("bob", 2), ("bob", 2)]
    assert [change_of(one)[0] for one in history] == ["registered", "target-set", "transferred", "removed"]
    assert list(STEPS) == list(range(12)) and set(MAX_STALE) == set(FOLLOWERS)

    seed = bytes(range(100, 132)).hex()
    with tempfile.TemporaryDirectory() as directory:
        place = pathlib.Path(directory)
        (place / "keys").mkdir()
        (place / "keys" / "a.json").write_text(f'{{"seed":"{seed}"}}')
        (place / "clean.log").write_text("nothing")
        assert files_with(place, [seed]) == ["keys/a.json"]
        assert files_with(place, [seed], place / "keys") == []
        for number, form in enumerate(forms_of(seed)):
            (place / f"leak-{number}").write_bytes(b"before " + form + b" after")
        assert len(files_with(place, [seed], place / "keys")) == len(forms_of(seed))
    # Beside this file. Only the self-test needs it.
    import rehearsal
    rehearsal.rehearsal(sys.modules[__name__])


# ----- Command line --------------------------------------------------------


def main() -> int:
    names = [name for name, *_ in PHASES]
    parser = argparse.ArgumentParser(description="TUR Network behind simulated home routers.")
    parser.add_argument("--output", help="where the evidence goes")
    parser.add_argument("--phases", default=",".join(names), help=f"which phases, of {','.join(names)}")
    parser.add_argument("--daemon", type=pathlib.Path, help="the program tur-networkd")
    parser.add_argument("--core", type=pathlib.Path, help="the program tur-network")
    parser.add_argument("--relay", type=pathlib.Path, help="the program tur-test-relay")
    parser.add_argument("--names", type=pathlib.Path, help="the program tur-names, for P10")
    parser.add_argument("--without-names", action="store_true",
                        help=f"leave out {' and '.join(NAMES_PHASES)}")
    parser.add_argument("--delay-ms", type=int, default=DEFAULT_DELAY_MS,
                        help="how late packets are that leave a router, the relay or a witness")
    parser.add_argument("--verdict", metavar="DIR", type=pathlib.Path, help="only read the results there")
    parser.add_argument("--self-test", action="store_true", help="only check this file")
    options = parser.parse_args()
    if options.self_test:
        return self_test()
    if options.verdict:
        try:
            results = json.loads((options.verdict / "results.json").read_text())
        except (OSError, ValueError) as error:
            print(f"harness error: there are no results: {error}")
            return 2
        code, reason = verdict(results)
        print(reason)
        return code
    options.phases = options.phases.split(",")
    if not options.output or not set(options.phases) <= set(names):
        parser.error("--output is needed, and --phases takes the names of phases")
    if options.without_names:
        options.phases = [name for name in options.phases if name not in NAMES_PHASES]
    if options.phases != ["P0"]:
        needed = ["daemon", "core", "relay"]
        if set(options.phases) & set(NAMES_PHASES):
            needed.append("names")
        for name in needed:
            program = getattr(options, name)
            if program is None or not os.access(program, os.X_OK):
                parser.error(f"--{name} does not name a program")
            setattr(options, name, program.resolve())
    return experiment(options)


if __name__ == "__main__":
    sys.exit(main())
