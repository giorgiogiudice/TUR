# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""P10 and P10b of run.py with invented programs, a part of its self-test.

Nothing here is evidence about TUR. No process is started and no namespace is
made: the commands of `tur-networkd` and `tur-names` are answered by a few lines
of Python, and the clock is invented too, so that the whole story takes less than
a second. It is there so that a mistake in the harness is found before the
programs are compiled, and to show that each kill criterion can be met: with one
fault at a time put in, the harness has to say so.
"""

from __future__ import annotations

import argparse
import contextlib
import io
import json
import pathlib
import subprocess
import tempfile

# Which life of the node at each place is there when P10 begins, as in a whole
# run: P3 replaces n1 and n2 twice, and the names of the new ones say so. In run
# 51263296689 the harness looked for n1 and found n1-3.
LIVES = {1: 3, 2: 3, 3: 1}

# What is wrong, and which kill criterion that meets.
FAULTS = {
    None: None,
    "a follower tells a wrong owner": "an owner that was never final",
    "the gateway goes on when it is cut off": "a name served beyond the limit",
    "a daemon writes down the key of an owner": "a secret key outside its directory",
    "a follower asks another follower": "a packet of the ledger to somebody else",
    "three of four witnesses are not enough": None,
    "a witness that was killed has lost its votes": None,
    "a follower says that it is a witness": None,
    "the block of the router does nothing": None,
}
# With these the test itself is broken, and nothing is learned about TUR.
NO_RESULT = {"a follower says that it is a witness", "the block of the router does nothing"}


def place_of(name: str) -> str:
    """Where the node with this name is."""
    return name.split("-")[0]


class Clock:
    """Takes the place of the module `time`."""

    def __init__(self, world: World):
        self.now, self.world = 1_800_000_000.0, world

    def time(self) -> float:
        return self.now

    def monotonic(self) -> float:
        return self.now

    def time_ns(self) -> int:
        return round(self.now * 1e9)

    def sleep(self, seconds: float) -> None:
        self.now += seconds
        self.world.passed(seconds)


class Process:
    """Takes the place of a program that runs."""

    def __init__(self):
        self.code: int | None = None

    def poll(self) -> int | None:
        return self.code

    def wait(self, _seconds: float) -> int | None:
        return self.code

    def send_signal(self, _signal: int) -> None:
        self.code = 0

    def kill(self) -> None:
        self.code = -9


class World:
    """One ledger and one state of everything, which all invented daemons tell."""

    def __init__(self, harness, fault: str | None):
        self.harness, self.fault = harness, fault
        self.clock = Clock(self)
        self.programs: dict = {}
        # The witnesses with a record of their votes. The others are silent.
        self.voters: set[str] = set()
        self.operations: dict[str, dict] = {}
        self.history: list[dict] = []
        self.record: dict | None = None
        self.height = 0
        self.cut = False
        self.verified = {"n3": 0, "others": 0}
        self.sites: dict[str, bytes] = {}
        self.copies: set[tuple[str, str]] = set()
        self.packets: list = []

    # What happens by itself.

    def quorum(self) -> bool:
        running = [name for name in self.voters if self.programs[name].alive()]
        return len(running) >= (4 if self.fault == "three of four witnesses are not enough" else 3)

    def passed(self, seconds: float) -> None:
        if not self.quorum():
            return
        self.verified["others"] = round(self.clock.now * 1000)
        if not self.cut:
            self.verified["n3"] = self.verified["others"]
        for operation in self.operations.values():
            announced = all(other["state"] == "final" for other in self.operations.values()
                            if other["word"] == "register-commit")
            if operation["state"] == "held" and announced:
                operation["state"] = "pending"
            elif operation["state"] == "pending":
                operation["waited"] += seconds
                if operation["waited"] > 3:
                    self.apply(operation)

    def apply(self, operation: dict) -> None:
        self.height += 3
        operation["state"] = "final"
        word, options, record = operation["word"], operation["options"], self.record

        def party(key: str) -> dict:
            return {"keys": [key], "threshold": 1}

        if word == "register-commit":
            return
        if word == "register":
            record = self.record = {"owner": party(operation["by"]), "epoch": 1, "version": 0, "target": None,
                                    "admins": [], "pending_transfer": None}
            change = {"registered": {"owner": record["owner"], "target": None}}
        elif word == "set-target":
            record["target"] = {"site": options["--target"], "pin": None}
            change = {"target-set": {"before": None, "after": record["target"]}}
        elif word == "transfer-start":
            record["pending_transfer"] = {"id": operation["id"], "to": party(options["--to"])}
            change = {"transfer-started": {"transfer": record["pending_transfer"]}}
        elif word == "transfer-accept":
            transfer, record["pending_transfer"] = record["pending_transfer"], None
            record["owner"], record["epoch"] = transfer["to"], 2
            change = {"transferred": {"transfer": transfer}}
        else:
            record["admins"].append({"key": options["--admin"]})
            change = {"admin-set": {"admin": record["admins"][0]}}
        record["version"] += 1
        self.history.append({"height": self.height, "operation": operation["id"], "epoch": record["epoch"],
                             "change": change})

    # What takes the place of functions of the harness.

    def launch(self, program, *_command: str) -> None:
        program.process = Process()
        program.control.touch()
        again = program.name in self.programs
        if again and program.name == "w4" and self.fault == "a witness that was killed has lost its votes":
            self.voters.discard("w4")
        self.programs[program.name] = program
        with program.log.open("a") as log:
            if program.kind == "n" and program.names:
                for witness in range(1, 5):
                    log.write(json.dumps({"event": "names_connected", "peer": f"fp-w{witness}",
                                          "dialled_here": True, "time_ms": self.clock.now * 1000}) + "\n")
                    self.talk(self.harness.outside_address(program.number), self.harness.witness_address(witness))
            # The witnesses that come back are started when there are keys.
            if self.fault == "a daemon writes down the key of an owner":
                log.write(next(iter(self.harness.OWNER_SECRETS), "") + "\n")
        # As long as a real one took in run 51263296689.
        self.clock.sleep(0.2)

    def talk(self, one: str, other: str) -> None:
        for ends in (one, other), (other, one):
            self.packets.append(self.harness.Packet(self.clock.now, "udp", *ends, 100, 58, "udp"))

    def between(self, start: float, end: float) -> list:
        return [packet for packet in self.packets if start <= packet.time <= end]

    def all(self) -> list:
        return self.packets

    def within(self, _namespace: str, *command: str, text: str | None = None, **_options):
        if self.fault == "the block of the router does nothing":
            return subprocess.CompletedProcess(command, 0, "packets 0 bytes 0", "")
        if "cutoff" in (text or ""):
            self.cut = True
        elif command[:3] == ("nft", "delete", "table"):
            self.cut = False
        return subprocess.CompletedProcess(command, 0, "packets 7 bytes 700", "")

    def browse(self, namespace: str, host: str, _path: str) -> tuple[int, dict, bytes]:
        node, subject = namespace.removeprefix(self.harness.PREFIX), host.split(".localhost")[0]
        headers, site = {}, subject
        if subject == self.harness.NAME:
            as_of = self.verified["n3" if node == "n3" else "others"]
            limit = self.harness.MAX_STALE[int(node[1:])] * 1000
            goes_on = self.fault == "the gateway goes on when it is cut off" and self.clock.now * 1000 < as_of + 20_000
            if self.clock.now * 1000 - as_of > limit and not goes_on:
                return 503, {}, b"TUR-NETWORK-NAMES-009"
            site = self.record["target"]["site"]
            headers = {"TUR-Name": subject, "TUR-Site": site, "TUR-Name-Epoch": str(self.record["epoch"]),
                       "TUR-Names-Verified-As-Of": str(as_of)}
        if (node, site) not in self.copies:
            return 404, {}, f"TUR-NETWORK-NAMES-011 {site}".encode()
        return 200, headers, self.sites[site]

    def run(self, program: str, *arguments: str, **_options):
        """Answers a command of one of the three programs."""
        assert arguments[-1] == "--json" or program == "tur-network", arguments
        if program == "tur-network":
            name = pathlib.Path(arguments[1]).parent.name
            answer, code, words = {"node": f"id-{name}"}, 0, ""
        elif program == "tur-names":
            answer, code, words = self.tool(list(arguments[:-1])), 0, ""
        else:
            name = pathlib.Path(arguments[1]).parent.parent.name
            answer, code, words = self.daemon(name, list(arguments[2:-1]))
        return subprocess.CompletedProcess(arguments, code, "" if answer is None else json.dumps(answer), words)

    def tool(self, arguments: list[str]) -> dict:
        if arguments[:2] == ["key", "new"]:
            file = pathlib.Path(arguments[2])
            file.parent.mkdir(exist_ok=True)
            seed = file.stem.encode().ljust(32, b"!").hex()
            file.write_text(json.dumps({"seed": seed}))
            return {"key": f"o-{file.stem}"}
        options = {}
        for place, word in enumerate(arguments):
            if word.startswith("--"):
                options[word] = arguments[place + 1] if place + 1 < len(arguments) else ""
        file = pathlib.Path(options["--out"])
        assert not file.exists(), file
        if arguments[0] == "genesis":
            assert arguments.count("--witness") == 4
            file.write_text("{}")
            return {"ledger": "invented"}
        operation = {"id": f"op-{file.stem}", "word": arguments[1], "options": options, "state": "new",
                     "by": f"o-{pathlib.Path(options['--key']).stem}", "waited": 0, "code": None}
        file.write_text(json.dumps(operation))
        return {"id": operation["id"]}

    def daemon(self, name: str, arguments: list[str]) -> tuple[dict | None, int, str]:
        if arguments[:2] == ["names", "witness-init"]:
            assert name[0] == "w" and name not in self.programs and name not in self.voters, name
            self.voters.add(name)
            return {"node": f"id-{name}"}, 0, ""
        program = self.programs[name]
        assert program.alive(), name
        if arguments[0] == "names":
            if not program.names:
                return None, 1, "TUR-NETWORK-NAMES-001"
            return self.about_names(name, arguments[1:])
        if arguments[0] == "status":
            others = [other for other in self.programs if {place_of(name), place_of(other)}
                      in ({"n1", "n2"}, {"n1", "n3"}) and other != name]
            peers = [{"node": f"id-{other}", "link": "connected", "path": "direct", "trusted": True}
                     for other in others]
            return {"node": f"id-{name}", "fingerprint": f"fp-{name}", "peers": peers}, 0, ""
        if arguments[0] == "peers":
            return {"peers": []}, 0, ""
        if arguments[:2] == ["site", "create"]:
            return {"site": f"site-{arguments[2]}"}, 0, ""
        if arguments[:2] == ["site", "publish"]:
            site = f"site-{arguments[4]}"
            self.sites[site] = (pathlib.Path(arguments[2]) / "index.html").read_bytes()
            self.copies.add((place_of(name), site))
            return {"state": "done"}, 0, ""
        if arguments[:2] == ["site", "fetch"]:
            self.copies.add((place_of(name), arguments[2]))
            return {"id": 1}, 0, ""
        if arguments[0] == "operations":
            return {"operations": [{"id": 1, "state": "done"}]}, 0, ""
        assert arguments[0] in ("revoke", "peer"), arguments
        return {}, 0, ""

    def about_names(self, name: str, arguments: list[str]) -> tuple[dict, int, str]:
        as_of = self.verified["n3" if place_of(name) == "n3" else "others"]
        fresh = {"height": self.height, "verified_as_of": as_of or None,
                 "standing": "current" if self.clock.now * 1000 - as_of < 10_000 else "unconfirmed"}
        record, word = self.record, arguments[0]
        if word in ("submit", "wait"):
            if word == "submit":
                given = json.loads(pathlib.Path(arguments[1]).read_text())
                operation = self.operations.setdefault(given["id"], given)
                self.hand_in(operation)
            operation = self.operations[arguments[1] if word == "wait" else given["id"]]
            told = {"operation": operation["id"], "state": operation["state"], "code": operation["code"]}
            return {"submission": told, "freshness": fresh}, int(operation["state"] != "final"), "not final"
        if word == "status":
            role = {"running": True, "evidence": 0, "silent_until": None if name in self.voters else 99}
            liar = self.fault == "a follower says that it is a witness" and place_of(name) == "n2"
            return {"role": "witness" if name[0] == "w" or liar else "follower", "freshness": fresh,
                    "witness": role if name[0] == "w" else None}, 0, ""
        if word == "tracked":
            return {"operations": []}, 0, ""
        if word == "history":
            return {"entries": self.history, "count": len(self.history), "freshness": fresh}, 0, ""
        if word == "resolve":
            return {"target": record["target"] if record else None, "freshness": fresh}, 0, ""

        def party(keys: dict) -> dict:
            return {"keys": [{"key": key} for key in keys["keys"]]}

        transfer = record and record["pending_transfer"]
        offer = transfer and {"name": self.harness.NAME, "transfer": transfer["id"], "from": party(record["owner"]),
                              "to": party(transfer["to"])}
        if word == "offers":
            return {"offers": [offer] if offer else [], "freshness": fresh}, 0, ""
        assert word == "show", arguments
        owner = record and party(record["owner"])
        # Only for a moment, so that the story goes on and the lie is found at its end.
        if owner and self.fault == "a follower tells a wrong owner" and place_of(name) == "n1" and record["epoch"] == 2:
            owner, self.fault = {"keys": [{"key": "o-mallory"}]}, None
        return {"owner": owner, "record": record, "offer": offer, "freshness": fresh,
                "next": record and {"epoch": record["epoch"], "version": record["version"]}}, 0, ""

    def hand_in(self, operation: dict) -> None:
        if operation["state"] != "new":
            return
        operation["state"] = "held" if operation["word"] == "register" else "pending"
        if operation["options"].get("--epoch", "1") == "1" and self.record and self.record["epoch"] == 2:
            operation["code"] = "TUR-NAMES-OP-003"
        elif self.record and operation["word"] == "set-target" and self.record["owner"]["keys"] != [operation["by"]]:
            operation["code"] = "TUR-NAMES-OWNER-003"
        if operation["code"]:
            operation["state"] = "refused"


def rehearse(harness, fault: str | None) -> dict:
    """Runs P10 and P10b with this fault. Returns the results."""
    world = World(harness, fault)
    places = {"time": world.clock, "run": world.run, "within": world.within, "browse": world.browse}
    kept = {name: getattr(harness, name) for name in places}
    launch = harness.Program.launch
    with tempfile.TemporaryDirectory() as directory, contextlib.redirect_stdout(io.StringIO()):
        options = argparse.Namespace(output=directory, phases=list(harness.NAMES_PHASES), delay_ms=20,
                                     daemon="tur-networkd", core="tur-network", names="tur-names")
        try:
            for name, value in places.items():
                setattr(harness, name, value)
            harness.Program.launch = lambda program, *command: world.launch(program, *command)
            lab = harness.Lab(options)
            try:
                lab.capture = world
                lab.relay = argparse.Namespace(certificate="invented.pem")

                def pair(one, other) -> None:
                    world.talk(harness.outside_address(one.number), harness.outside_address(other.number))

                lab.pair = pair
                for number in harness.FOLLOWERS:
                    lab.add_node(number, LIVES[number])
                for one in range(1, 5):
                    world.talk(harness.witness_address(one), harness.witness_address(one % 4 + 1))
                if fault == "a follower asks another follower":
                    world.clock.sleep(0.5)
                    world.talk(harness.outside_address(4), harness.witness_address(1))
                for name, title, limit, work in harness.PHASES:
                    if name in harness.NAMES_PHASES:
                        harness.run_phase(lab, name, title, limit, work)
                return lab.results | {"text": harness.summary(lab.results)}
            finally:
                harness.shutil.rmtree(lab.work, ignore_errors=True)
        finally:
            harness.Program.launch = launch
            harness.OWNER_SECRETS.clear()
            for name, value in kept.items():
                setattr(harness, name, value)


def rehearsal(harness) -> None:
    """Fails if the harness does not say what happened."""
    for fault, criterion in FAULTS.items():
        results = rehearse(harness, fault)
        story, after = results["phases"]
        shown = json.dumps([{key: one.get(key) for key in ("status", "outcome", "error", "where")}
                            | {"failed": [entry for entry in one["assertions"] if not entry["held"]]}
                            for one in (story, after)], indent=1)[:6000]
        kill = story["measurements"]["kill_criteria_met"]
        met = [name for name, value in kill.items() if value is True]
        steps = {step["step"]: step for step in story["measurements"]["steps"]}
        assert after["outcome"] == harness.HELD, (fault, shown)
        assert met == ([criterion] if criterion else []), (fault, met, shown)
        if fault is None:
            assert story["outcome"] == harness.HELD, shown
            assert all(step["ran"] and step["held"] for step in story["measurements"]["steps"]), shown
            assert harness.verdict(results)[0] == 0
            assert set(kill.values()) == {False}, kill
            ages = story["measurements"]["answers_of_a_gateway_under_the_name"]
            assert ages["count"] and ages["oldest_confirmation_ms"]["n3"] is not None, ages
        elif fault in NO_RESULT:
            assert story["outcome"] == harness.HARNESS_ERROR, (fault, shown)
            code, reason = harness.verdict(results)
            assert code == 2 and "against the hypothesis" in reason and "apart from that" not in reason, reason
            assert "assertion failed" not in results["text"] and "did not set this up" in results["text"]
        else:
            assert story["outcome"] == harness.FAILED, (fault, shown)
            assert harness.verdict(results)[0] == 1 and "assertion failed" in results["text"]
        if fault == "a follower says that it is a witness":
            # The story ends where it ended in run 51263296689. All that is known
            # by then is where the packets went.
            assert not steps[0]["ran"] and steps[1]["seconds"] is None and steps[11]["ran"], shown
            assert list(kill.values()) == [harness.NOT_JUDGED] * 3 + [False], kill
            assert all(entry["held"] is not False or entry.get("setup") for entry in story["assertions"]), shown
        if fault == "three of four witnesses are not enough":
            ran = [step["step"] for step in story["measurements"]["steps"] if step["ran"]]
            assert ran == [0, 1, 2, 3, 11], (ran, shown)
            assert "did not get to its end" in results["text"]
