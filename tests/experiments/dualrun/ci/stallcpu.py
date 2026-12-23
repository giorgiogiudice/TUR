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

Every command is bounded (COMMAND_TIMEOUT_S, by the QMP client), the whole capture too (TOTAL_S), and
nothing here raises: a failure is part of the record.
"""

from __future__ import annotations

import pathlib
import re
import time

INSTRUCTIONS = 12
SAMPLES = 2
SAMPLE_GAP_S = 5
COMMAND_TIMEOUT_S = 5
TOTAL_S = 45
VCPUS_MOST = 8

# `info registers` of an x86 processor, line by line (QEMU 8.2): what may be kept.
_REGISTERS = re.compile(r"^(CPU#\d+$|[RE](AX|SI|IP)=|R8 ?=|R12=|(ES|CS|SS|DS|FS|GS|LDT|TR|GDT|IDT) ?=|CR0=|DR[06]=|EFER=)")
_INSTRUCTION = re.compile(r"^(0x)?[0-9a-f]{4,16}:\s")
_LAPIC = re.compile(r"^(dumping local APIC state|LVT|Timer|SPIV|ICR|ESR|ISR|IRR|APR|TPR)", re.I)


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


def _sample(ask: _Asker, number: int, at_s) -> tuple[list[str], dict]:
    lines = [f"# sample {number}, {at_s} s after QEMU started. Registers and at most {INSTRUCTIONS} instructions per "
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
        code, _ = keep(ask.monitor(f"x /{INSTRUCTIONS}i $pc", cpu=index), _INSTRUCTION, INSTRUCTIONS)
        lines += ["", f"## cpu {index}: x /{INSTRUCTIONS}i $pc"] + (code or ["no instruction could be read"])
        lapic, _ = keep(ask.monitor("info lapic", cpu=index), _LAPIC)
        lines += ["", f"## cpu {index}: info lapic"] + (lapic or ["no answer"])
    return lines, where


def capture(machine) -> dict:
    """Two samples into OUT/sessions/<start>/stall-cpu-1.txt and -2.txt; returns the record. Never raises."""
    record: dict = {"files": [], "vcpus": {}, "errors": []}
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
    except Exception as error:  # noqa: BLE001
        record["errors"].append(f"{type(error).__name__}: {error}"[:200])
    return record
