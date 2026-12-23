#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of the register capture of a stalled start (ci/stallcpu.py) and of the QMP client's handling of a
command that timed out (dualrunlib/qmp.py), against a stand-in for QEMU's control socket.

    python3 -B test_stallcpu.py        (no QEMU; run by ci/lint.sh)

The monitor's answers are written in the form of QEMU 8.2 from its documentation and source as remembered; the
form a real QEMU gives was not compared here.
"""

from __future__ import annotations

import json
import pathlib
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

CI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(CI))
sys.path.insert(0, str(CI.parent))
sys.dont_write_bytecode = True

import stallcpu  # noqa: E402
from dualrunlib.qmp import Qmp, QmpError  # noqa: E402

SECRET = "5365637265744d656d6f7279"            # what a vector register would hold of a copied page


def registers(cpu: int, pc: str, halted: int) -> str:
    return (f"\nCPU#{cpu}\n"
            "RAX=0000000000000001 RBX=0000000000000000 RCX=00000000c0000080 RDX=0000000000000000\n"
            "RSI=0000000000000000 RDI=0000000000000000 RBP=0000000000000000 RSP=000000007eb3c000\n"
            "R8 =0000000000000000 R9 =0000000000000000 R10=0000000000000000 R11=0000000000000000\n"
            "R12=0000000000000000 R13=0000000000000000 R14=0000000000000000 R15=0000000000000000\n"
            f"RIP={pc} RFL=00000046 [---Z-P-] CPL=0 II=0 A20=1 SMM=0 HLT={halted}\n"
            "ES =0030 0000000000000000 ffffffff 00cf9300 DPL=0 DS   [-WA]\n"
            "CS =0038 0000000000000000 ffffffff 00af9a00 DPL=0 CS64 [-R-]\n"
            "LDT=0000 0000000000000000 0000ffff 00008200 DPL=0 LDT\n"
            "GDT=     000000007f5dc000 00000047\n"
            "CR0=80010033 CR2=0000000000000000 CR3=000000007f801000 CR4=00000668\n"
            "DR0=0000000000000000 DR1=0000000000000000 DR2=0000000000000000 DR3=0000000000000000\n"
            "DR6=00000000ffff0ff0 DR7=0000000000000400\n"
            "EFER=0000000000000d00\n"
            f"FCW=037f FSW=0000 [ST=0] FTW=00 MXCSR=00001f80\nFPR0={SECRET}0000 0000\n"
            f"XMM00={SECRET}00000000 XMM01={SECRET}00000000\nYMM00={SECRET}\nCode={SECRET}\n")


# As QEMU 8.2 prints them (the forms are from its source as remembered, not from a run), each with a line of a kind
# not foreseen, which must be dropped.
MACHINE = {
    "info pic": "ioapic0: ver=0x20 id=0x00 sel=0x26 (redir[11])\r\n  pin 4  0x0000000000000941 dest=1 vec=65  active-hi edge"
                "         fixed  logical\r\n  IRR      (none)\r\n  Remote IRR (none)\r\npic0: irr=00 imr=ff isr=00 hprio=0 "
                f"irq_base=00 rr_sel=0 elcr=00 fnm=0\r\nmemory: {SECRET}\r\n",
    "info irq": f"IRQ statistics for ioapic:\r\n 4: 1123\r\n{SECRET}\r\n",
    "info block": "win (#block142): /work/vm/windows.img (raw)\r\n    Attached to:      /machine/peripheral-anon/device[2]\r\n"
                  f"    Cache mode:       writeback, direct\r\n{SECRET}\r\n",
    "info blockstats": f"win: rd_bytes=10 wr_bytes=20 rd_operations=3 wr_operations=4\r\n{SECRET}\r\n",
    "info pci": "  Bus  0, device   3, function 0:\r\n    Class 0264: PCI device 1b36:0010\r\n      IRQ 11, pin A\r\n"
                f"      BAR0: 64 bit memory at 0xc0000000 [0xc0003fff].\r\n      id \"\"\r\n{SECRET}\r\n",
    "info qtree": "bus: main-system-bus\r\n  type System\r\n  dev: nvme, id \"\"\r\n    serial = \"PCNVME0001\"\r\n"
                  f"    class Class 0108, addr 00:03.0, pci id 1b36:0010 (sub 1af4:1100)\r\n{SECRET}\r\n",
}


class Monitor:
    """QEMU's side of a QMP socket: answers from a function, in its own thread."""

    def __init__(self, answer):
        self.folder = tempfile.TemporaryDirectory(prefix="qmp-test-")
        self.path = str(pathlib.Path(self.folder.name) / "qmp.sock")
        self.answer, self.asked = answer, []
        self.server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.server.bind(self.path)
        self.server.listen(1)
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        peer, _ = self.server.accept()
        with peer, peer.makefile("rwb") as stream:
            self.talk(stream)

    def talk(self, stream):
        try:
            stream.write(b'{"QMP": {}}\n')
            stream.flush()
            for line in stream:
                message = json.loads(line)
                self.asked.append(message)
                value = {} if message["execute"] == "qmp_capabilities" else self.answer(message)
                reply = value if isinstance(value, dict) and "error" in value else {"return": value}
                stream.write(json.dumps(dict(reply, id=message["id"])).encode() + b"\n")
                stream.flush()
        except (OSError, ValueError):
            pass

    def close(self):
        self.server.close()
        self.folder.cleanup()


class Machine:
    def __init__(self, qmp, out):
        self.qmp, self.out, self.started = qmp, out, time.time()

    def seconds(self):
        return round(time.time() - self.started, 1)

    def cpu_seconds(self):
        return 1.0


class ClockSample(unittest.TestCase):
    PIC = "ioapic0: ver=0x20 id=0x00 sel=0x26 (redir[11])\r\n  pin 0  0x1 dest=0\r\n  pin 2  0x02000000000008d1 dest=2 vec=209\r\n" \
          "  pin 3  0x0700000000000980 dest=7 vec=128\r\n  pin 23 0x1 dest=0\r\n"

    def ask(self, answer):
        monitor = Monitor(answer)
        self.addCleanup(monitor.close)
        qmp = Qmp(monitor.path, timeout=20)
        self.addCleanup(qmp.close)
        return Machine(qmp, pathlib.Path("."))

    def test_the_lines_and_pins(self):
        said = {"info irq": "IRQ statistics for kvm-ioapic:\r\n 0: 43365\r\n 4: 1416\r\n" + SECRET + "\r\nIRQ statistics for kvm-i8259:\r\n 0: 7\r\n",
                "info pic": self.PIC + SECRET + "\r\n"}
        record = stallcpu.clock_sample(self.ask(lambda m: said[m["arguments"]["command-line"]]))
        self.assertEqual(record["lines"], {"0": 43365, "4": 1416})          # the I/O APIC's, not the old controller's
        self.assertEqual([p.split()[1] for p in record["pins"]], ["2", "3"])
        self.assertNotIn(SECRET, json.dumps(record))
        self.assertEqual(stallcpu.clock_sample(object())["lines"], {})

    def test_the_invariant_time_counter(self):
        def answer(message):
            return [{"cpu-index": 0, "qom-path": "/cpu0"}] if message["execute"] == "query-cpus-fast" else \
                message["arguments"] == {"path": "/cpu0", "property": "invtsc"}
        self.assertIs(stallcpu.invariant_tsc(self.ask(answer)), True)
        self.assertIsNone(stallcpu.invariant_tsc(object()))


class Capture(unittest.TestCase):
    def capture(self, answer, **limits) -> tuple[dict, str, list]:
        monitor = Monitor(answer)
        self.addCleanup(monitor.close)
        folder = tempfile.TemporaryDirectory(prefix="stall-test-")
        self.addCleanup(folder.cleanup)
        qmp = Qmp(monitor.path, timeout=20)
        self.addCleanup(qmp.close)
        with mock.patch.multiple(stallcpu, SAMPLE_GAP_S=0.01, **limits):
            record = stallcpu.capture(Machine(qmp, pathlib.Path(folder.name)))
        self.qmp = qmp
        text = "".join(p.read_text() for p in sorted(pathlib.Path(folder.name).iterdir()))
        return record, text, monitor.asked

    def answer(self, message):
        if message["execute"] == "query-cpus-fast":
            return [{"cpu-index": n, "thread-id": 100 + n, "qom-path": "/x", "target": "x86_64"} for n in range(2)]
        arguments = message.get("arguments", {})
        line, cpu = arguments.get("command-line"), arguments.get("cpu-index")
        if line == "info registers -a":
            self.samples = getattr(self, "samples", 0) + 1
            return registers(0, "000000007eb4a5d3", 1) + registers(1, f"fffff8000012345{self.samples}", 0)
        if line == "x /12i $pc":
            return "".join(f"0x{0x7eb4a5d3 + n:016x}:  90                       nop      \r\n" for n in range(20)) \
                if cpu == 1 else "Cannot access memory\r\n"
        if line == "info lapic":
            return f"dumping local APIC state for CPU {cpu}\n\nLVTT\t 0x000000ef\nIRR\t 239\nunknown {SECRET}\n"
        if message["execute"] == "query-stats":
            return [{"provider": "kvm", "qom-path": "/machine/unattached/device[0]", "stats": [
                {"name": "halt_exits", "value": 7}, {"name": "irq_injections", "value": 9},
                {"name": "halt_poll_fail_hist", "value": [1, 2]}, {"name": SECRET, "value": 1}]}]
        return MACHINE.get(line, "VM status: running\r\n")

    def test_two_samples_say_where_every_processor_is(self):
        record, text, asked = self.capture(self.answer)
        self.assertEqual(record["errors"], [])
        self.assertEqual(record["files"], ["stall-cpu-1.txt", "stall-cpu-2.txt"])
        self.assertEqual([(p["pc"], p["hlt"], p["cpl"]) for p in record["vcpus"]["0"]], [("000000007eb4a5d3", 1, 0)] * 2)
        self.assertEqual([p["pc"][-1] for p in record["vcpus"]["1"]], ["1", "2"])        # it moved between the samples
        self.assertEqual(len(record["qemu_cpu_s"]), 3)
        self.assertIn("VM status: running", text)
        self.assertIn("LVTT", text)
        self.assertIn("no instruction could be read", text)
        self.assertEqual(text.count("nop"), 2 * stallcpu.INSTRUCTIONS)                    # never more than a dozen
        # The processor is QMP's argument, never the monitor's `cpu N`, whose effect ends with its command.
        lines = [m["arguments"] for m in asked if m["execute"] == "human-monitor-command"]
        self.assertEqual([a["cpu-index"] for a in lines if a["command-line"].startswith("x ")], [0, 1, 0, 1])
        self.assertFalse(any(a["command-line"].startswith("cpu ") for a in lines))

    def test_no_memory_contents_are_kept_or_asked_for(self):
        _, text, asked = self.capture(self.answer)
        self.assertNotIn(SECRET, text)
        for word in ("XMM", "YMM", "FPR", "Code="):
            self.assertNotIn(word, text)
        self.assertEqual({m["arguments"]["command-line"] for m in asked if m["execute"] == "human-monitor-command"},
                         {"info status", "info registers -a", "x /12i $pc", "info lapic", *MACHINE})
        self.assertEqual({m["execute"] for m in asked},
                         {"qmp_capabilities", "query-cpus-fast", "query-stats", "human-monitor-command"})

    def test_the_machine_around_the_processors(self):
        record, text, asked = self.capture(self.answer)
        self.assertEqual(record["machine_files"], ["stall-machine-1.txt", "stall-machine-2.txt"])
        for said in ("pin 4  0x0000000000000941", "4: 1123", "win: rd_bytes=10", "BAR0: 64 bit", "dev: nvme",
                     "/machine/unattached/device[0]: halt_exits=7 irq_injections=9\n", "(1 other lines dropped)"):
            self.assertIn(said, text)
        self.assertNotIn(SECRET, text)
        lines = [m["arguments"]["command-line"] for m in asked if m["execute"] == "human-monitor-command"]
        self.assertEqual((lines.count("info qtree"), lines.count("info blockstats")), (1, 2))   # the tree once

    def test_a_good_resume_is_sampled_once_without_instructions_and_the_guard_keeps_it(self):
        monitor = Monitor(self.answer)
        self.addCleanup(monitor.close)
        with tempfile.TemporaryDirectory(prefix="good-test-") as folder:
            out = pathlib.Path(folder)
            qmp = Qmp(monitor.path, timeout=20)
            self.addCleanup(qmp.close)
            record = stallcpu.capture_good(Machine(qmp, out))
            self.assertEqual((record["files"], record["errors"]), (["good-cpu.txt", "good-machine.txt"], []))
            text = "".join((out / name).read_text() for name in record["files"])
            self.assertIn("RIP=", text)
            self.assertNotIn(SECRET, text)
            self.assertFalse(any(m.get("arguments", {}).get("command-line", "").startswith("x ") for m in monitor.asked))
            stallcpu.capture(Machine(qmp, out))
            names = {p.name for p in out.iterdir()}
            done = subprocess.run([sys.executable, "-B", str(CI / "artifact-guard.py"), folder], capture_output=True, text=True)
            self.assertIn("0 file(s) removed", done.stdout)
            self.assertEqual({p.name for p in out.iterdir()}, names | {"artifact-guard.json"})
        self.assertTrue(stallcpu.capture_good(object())["errors"])

    def test_refused_commands_are_recorded(self):
        record, text, _ = self.capture(lambda message: {"error": {"desc": "no such command"}})
        self.assertEqual(len(record["files"]), 2)
        self.assertTrue(all("no such command" in e for e in record["errors"]) and record["errors"])
        self.assertEqual(record["vcpus"], {})

    def test_a_stuck_monitor_is_given_up_and_its_late_answer_is_not_taken_for_another(self):
        def slow(message):
            if message.get("arguments", {}).get("command-line") == "info registers -a":
                time.sleep(0.6)
            return self.answer(message)
        started = time.monotonic()
        record, _, asked = self.capture(slow, COMMAND_TIMEOUT_S=0.2)
        self.assertLess(time.monotonic() - started, 2)
        self.assertEqual(len(record["errors"]), 1, record)
        self.assertIn("info registers -a: QmpError", record["errors"][0])
        self.assertEqual(record["files"], ["stall-cpu-1.txt"])
        self.assertEqual(asked[-1]["arguments"]["command-line"], "info registers -a")     # nothing sent after it
        # The next command (the power button, in the harness) gets its own answer, and its usual time.
        self.assertEqual(self.qmp.command("human-monitor-command", **{"command-line": "info status"}),
                         "VM status: running\r\n")
        self.assertEqual(self.qmp.sock.gettimeout(), 20)

    def test_nothing_raises(self):
        class Broken:
            def command(self, name, timeout=None, **arguments):
                raise QmpError("QEMU closed the control socket")
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(stallcpu, "SAMPLE_GAP_S", 0):
            self.assertTrue(stallcpu.capture(Machine(Broken(), folder))["errors"])
            self.assertTrue(stallcpu.capture(Machine(Broken(), "/nonexistent/folder"))["errors"])
            self.assertTrue(stallcpu.capture(object())["errors"])


if __name__ == "__main__":
    unittest.main()
