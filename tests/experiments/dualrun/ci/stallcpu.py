# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Where are the virtual processors of a start that never reached the agent?

Run 48697718409 (report 5.24): a resume from hibernation stopped with one virtual processor at about
99 % and the others idle. Nothing kept said where that processor was. `capture` asks QEMU's monitor,
before the harness touches the machine with a key or the power button: twice, SAMPLE_GAP_S apart, so that
a loop (the program counter stays within a few instructions) can be told from progress.

WHAT MAY BE KEPT, AND WHAT MAY NOT (binding: these files are uploaded). Nothing from the contents of
Windows' disk or memory is uploaded in any encoding. Kept: the general, segment, control and debug
registers, the local interrupt controller's state, and at most INSTRUCTIONS instructions at each program
counter: code addresses and instruction bytes of the boot path. Never asked for: a range of memory, the
stack, a string. The floating-point and vector registers, which `info registers` prints too, are dropped
before anything is written (`keep_registers`): a processor that copies or decrypts memory holds sixteen
bytes of it in each of them. The filters are lists of what is allowed, so that a line of a kind not foreseen
here is dropped and counted, not kept.

Reading a virtual processor's registers makes KVM leave the guest for a moment. That could itself wake a
processor that waits for an interrupt it missed, so the record says what QEMU's processor time was before and
after, and whether the agent answers afterwards: a start that this capture woke is not credited to the key.

Report 5.30 adds the rest of the machine as QEMU's monitor prints it (`_machine`, files stall-machine-1.txt and
-2.txt): the interrupt controllers, each processor's interrupt and halt counters from KVM, the disk's request
counters, the PCI devices with their windows, the device tree with its properties, and the size and hash of the
picture. All of it is QEMU's own state; none of these commands prints guest memory, and each answer passes a list of
allowed line forms all the same. QEMU has no monitor command for the state of its NVMe controller's queues: the
request counters, read twice, say whether requests still complete, not whether one is stuck. `capture_good` takes one
such sample, without instructions, of a start that did answer, to compare with.

Every command is bounded (COMMAND_TIMEOUT_S, by the QMP client), the whole capture too (TOTAL_S), and
nothing here raises: a failure is part of the record.
"""

from __future__ import annotations

import pathlib
import re
import struct
import time

import watchdog

INSTRUCTIONS = 12
SAMPLES = 2
SAMPLE_GAP_S = 5
COMMAND_TIMEOUT_S = 5
TOTAL_S = 45
VCPUS_MOST = 8
GOOD_TOTAL_S = 15
TREE_LINES = 500

# `info registers` of an x86 processor, line by line (QEMU 8.2): what may be kept.
_REGISTERS = re.compile(r"^(CPU#\d+$|[RE](AX|SI|IP)=|R8 ?=|R12=|(ES|CS|SS|DS|FS|GS|LDT|TR|GDT|IDT) ?=|CR0=|DR[06]=|EFER=)")
_INSTRUCTION = re.compile(r"^(0x)?[0-9a-f]{4,16}:\s")
_LAPIC = re.compile(r"^(dumping local APIC state|LVT|Timer|SPIV|ICR|ESR|ISR|IRR|APR|TPR)", re.I)

# The machine's state (QEMU 8.2's monitor), line by line: what may be kept.
_MACHINE = {
    "info pic": re.compile(r"^(pic\d+: |ioapic\d*: |pin +\d+ |IRR\b|Remote IRR\b)"),
    "info irq": re.compile(r"^(IRQ statistics |\d+: \d+$)"),
    "info block": re.compile(r"^([\w#.-]+( \(#block\d+\))?: |Attached to: |Cache mode: |Removable device: |Backing file: )"),
    "info blockstats": re.compile(r"^[\w#.-]+( \(#block\d+\))?: rd_bytes=\d+ "),
    "info pci": re.compile(r"^(Bus +\d+, device|[A-Z][\w /.-]*: PCI device|PCI subsystem|IRQ \d|BAR\d: |BUS \d|secondary bus"
                           r"|subordinate bus|IO range|memory range|prefetchable memory|id \")"),
    "info qtree": re.compile(r"^(bus: |type |dev: |gpio-(in|out) |irq \d|mmio |class |bar \d+: |addr |[\w.\[\]-]+ = )"),
}
_VCPU_COUNTERS = {"exits", "halt_exits", "halt_wakeup", "halt_successful_poll", "irq_injections", "nmi_injections",
                  "irq_exits", "irq_window_exits", "nmi_window_exits", "io_exits", "mmio_exits", "hypercalls",
                  "signal_exits", "request_irq_exits", "blocking"}


def keep(text: str, allowed: re.Pattern, most: int | None = None) -> tuple[list[str], int]:
    """The lines `allowed` matches (at most `most`), and how many others were dropped."""
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    kept = [line[:240] for line in lines if allowed.match(line)][:most]
    return kept, len(lines) - len(kept)


def keep_registers(text: str) -> tuple[list[str], int]:
    return keep(text, _REGISTERS)


def positions(registers: list[str]) -> dict[str, dict]:
    """Per virtual processor of `info registers -a`: the program counter, halted or not, the privilege level."""
    found: dict[str, dict] = {}
    current = None
    for line in registers:
        if line.startswith("CPU#"):
            current = found.setdefault(line[4:], {})
        match = re.match(r"[RE]IP=([0-9a-f]+)", line)
        if match and current is not None:
            current["pc"] = match.group(1)
            for name in ("CPL", "HLT"):
                value = re.search(rf"\b{name}=(\d)", line)
                if value:
                    current[name.lower()] = int(value.group(1))
    return found


class _Asker:
    """One command at a time; after a command that timed out no other is sent (QEMU's monitor is stuck)."""

    def __init__(self, qmp, until: float):
        self.qmp, self.until, self.errors, self.stopped = qmp, until, [], False

    def __call__(self, name: str, **arguments):
        left = self.until - time.monotonic()
        what = str(arguments.get("command-line", name))
        if self.stopped or left <= 0:
            if not self.stopped:
                self.errors.append(f"{what}: not sent, the capture's {TOTAL_S} s are used up")
                self.stopped = True
            return None
        started = time.monotonic()
        limit = min(COMMAND_TIMEOUT_S, left)
        try:
            return self.qmp.command(name, timeout=limit, **arguments)
        except Exception as error:  # noqa: BLE001  (whatever it is, the phase goes on)
            self.errors.append(f"{what}: {type(error).__name__}: {error}"[:200])
            if time.monotonic() - started >= limit * 0.9:
                self.stopped = True
            return None

    def monitor(self, line: str, cpu: int | None = None) -> str:
        """A monitor command. The processor is QMP's own argument: `cpu N` would not outlive its command, because
        every human-monitor-command gets a monitor of its own."""
        arguments: dict = {"command-line": line}
        if cpu is not None:
            arguments["cpu-index"] = cpu
        answer = self("human-monitor-command", **arguments)
        return answer if isinstance(answer, str) else ""


def _picture(ask: _Asker, machine) -> str:
    """The display: the picture's size (the mode the guest or its firmware set) and hash. The picture is deleted."""
    folder = getattr(machine, "run", None)
    if folder is None:
        return "not asked"
    path = pathlib.Path(folder) / "display-now.png"
    try:
        ask("screendump", filename=str(path), format="png")
        head = path.read_bytes()[:24]
        if head[:8] != b"\x89PNG\r\n\x1a\n":
            return "no picture"
        width, height = struct.unpack(">II", head[16:24])
        return f"{width} x {height}, picture {str(watchdog.screen_hash(path))[:16]}"
    except (OSError, struct.error) as error:
        return f"no picture ({type(error).__name__})"
    finally:
        path.unlink(missing_ok=True)


def _counters(answer) -> list[str]:
    """QMP `query-stats` for the virtual processors: KVM's own counters, whole numbers of the names allowed only."""
    lines = []
    for entry in answer if isinstance(answer, list) else []:
        if not isinstance(entry, dict):
            continue
        numbers = [f"{s['name']}={int(s['value'])}" for s in entry.get("stats") or [] if isinstance(s, dict)
                   and s.get("name") in _VCPU_COUNTERS and isinstance(s.get("value"), (int, bool))]
        lines.append(f"{str(entry.get('qom-path'))[:80]}: {' '.join(numbers)}")
    return lines[:VCPUS_MOST]


def _machine(ask: _Asker, machine, number: int, at_s, tree: bool) -> list[str]:
    """One look at the machine around the processors. `tree`: the device tree too, which hardly changes."""
    lines = [f"# sample {number}, {at_s} s after QEMU started. QEMU's own device state; no guest memory (ci/stallcpu.py)",
             "", "## the display", _picture(ask, machine)]
    lines += ["", "## query-stats, virtual processors"] + (_counters(
        ask("query-stats", target="vcpu", providers=[{"provider": "kvm"}])) or ["no answer"])
    for command, allowed in _MACHINE.items():
        if command == "info qtree" and not tree:
            continue
        kept, dropped = keep(ask.monitor(command), allowed, TREE_LINES)
        lines += ["", f"## {command} ({dropped} other lines dropped)"] + (kept or ["no answer"])
    return lines


def _sample(ask: _Asker, number: int, at_s, instructions: bool = True) -> tuple[list[str], dict]:
    what = f"Registers and at most {INSTRUCTIONS} instructions" if instructions else "Registers"
    lines = [f"# sample {number}, {at_s} s after QEMU started. {what} per "
             "virtual processor; no memory contents (ci/stallcpu.py)"]
    status = " ".join(ask.monitor("info status").split())[:120]
    lines += ["", "## info status", status]
    cpus = ask("query-cpus-fast")
    indexes = [c["cpu-index"] for c in cpus if isinstance(c, dict) and isinstance(c.get("cpu-index"), int)][:VCPUS_MOST] \
        if isinstance(cpus, list) else []
    lines += ["", "## query-cpus-fast"]
    lines += [f"cpu-index {c.get('cpu-index')} thread-id {c.get('thread-id')}" for c in cpus if isinstance(c, dict)] \
        if isinstance(cpus, list) else ["no answer"]
    registers, dropped = keep_registers(ask.monitor("info registers -a"))
    lines += ["", f"## info registers -a ({dropped} other lines dropped: floating-point and vector registers)"] + registers
    where = positions(registers)
    for index in indexes or sorted(int(n) for n in where):
        if instructions:
            code, _ = keep(ask.monitor(f"x /{INSTRUCTIONS}i $pc", cpu=index), _INSTRUCTION, INSTRUCTIONS)
            lines += ["", f"## cpu {index}: x /{INSTRUCTIONS}i $pc"] + (code or ["no instruction could be read"])
        lapic, _ = keep(ask.monitor("info lapic", cpu=index), _LAPIC)
        lines += ["", f"## cpu {index}: info lapic"] + (lapic or ["no answer"])
    return lines, where


def capture(machine) -> dict:
    """Two samples into OUT/sessions/<start>/stall-cpu-1.txt and -2.txt, and the machine's state beside each into
    stall-machine-1.txt and -2.txt; returns the record. Never raises."""
    record: dict = {"files": [], "machine_files": [], "vcpus": {}, "errors": []}
    try:
        record["at_s"] = machine.seconds()
        record["qemu_cpu_s"] = [machine.cpu_seconds()]
        ask = _Asker(machine.qmp, time.monotonic() + TOTAL_S)
        record["errors"] = ask.errors
        for number in range(1, SAMPLES + 1):
            if number > 1:
                time.sleep(SAMPLE_GAP_S)
            at_s = machine.seconds()
            lines, where = _sample(ask, number, at_s)
            path = pathlib.Path(machine.out) / f"stall-cpu-{number}.txt"
            path.write_text("\n".join(lines) + "\n")
            record["files"].append(path.name)
            for cpu, position in where.items():
                record["vcpus"].setdefault(cpu, []).append(dict(position, at_s=at_s))
            record["qemu_cpu_s"].append(machine.cpu_seconds())
            if ask.stopped:
                break
            path = pathlib.Path(machine.out) / f"stall-machine-{number}.txt"
            path.write_text("\n".join(_machine(ask, machine, number, at_s, number == 1)) + "\n")
            record["machine_files"].append(path.name)
    except Exception as error:  # noqa: BLE001
        record["errors"].append(f"{type(error).__name__}: {error}"[:200])
    return record


CLOCK_TOTAL_S = 6
_PINS = re.compile(r"^pin +([2348]) ")          # the clock, the second and the first serial port, the real-time clock


def clock_sample(machine) -> dict:
    """The interrupt lines' counters and four pins of the I/O APIC, now: {"at_s", "lines": {line: count}, "pins"}. Two of
    these give a line's rate (clock.rate). The same two monitor commands and the same filters as `_machine`; no register,
    no memory. Never raises: without an answer `lines` is empty."""
    record: dict = {"at_s": None, "lines": {}, "pins": []}
    try:
        ask = _Asker(machine.qmp, time.monotonic() + CLOCK_TOTAL_S)
        counted, _ = keep(ask.monitor("info irq"), _MACHINE["info irq"])
        record["at_s"] = machine.seconds()
        ioapic = False
        for line in counted:
            if line.startswith("IRQ statistics"):
                ioapic = "ioapic" in line
            elif ioapic:
                number, value = line.split(":")
                record["lines"][number] = int(value)
        record["pins"] = keep(ask.monitor("info pic"), _PINS)[0]
        if ask.errors:
            record["errors"] = ask.errors
    except Exception as error:  # noqa: BLE001
        record["errors"] = [f"{type(error).__name__}: {error}"[:200]]
    return record


def invariant_tsc(machine) -> bool | None:
    """Does QEMU show the guest an invariant time counter (its processor property `invtsc`, after QEMU dropped what the
    host does not have)? None if it could not be asked. Never raises."""
    try:
        cpus = machine.qmp.command("query-cpus-fast", timeout=COMMAND_TIMEOUT_S)
        value = machine.qmp.command("qom-get", timeout=COMMAND_TIMEOUT_S, path=cpus[0]["qom-path"], property="invtsc")
        return value if isinstance(value, bool) else None
    except Exception:  # noqa: BLE001
        return None


def capture_good(machine) -> dict:
    """One sample of a resumed start that answered, before it is asked to shut down: OUT/sessions/<start>/good-cpu.txt
    (registers and the local interrupt controllers, no instructions) and good-machine.txt. Never raises."""
    record: dict = {"files": [], "errors": []}
    try:
        began = time.monotonic()
        ask = _Asker(machine.qmp, began + GOOD_TOTAL_S)
        record["errors"], record["at_s"] = ask.errors, machine.seconds()
        lines, _ = _sample(ask, 1, record["at_s"], instructions=False)
        for name, text in (("good-cpu.txt", lines), ("good-machine.txt", _machine(ask, machine, 1, record["at_s"], True))):
            (pathlib.Path(machine.out) / name).write_text("\n".join(text) + "\n")
            record["files"].append(name)
        record["took_s"] = round(time.monotonic() - began, 2)
    except Exception as error:  # noqa: BLE001
        record["errors"].append(f"{type(error).__name__}: {error}"[:200])
    return record
