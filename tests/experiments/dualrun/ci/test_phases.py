#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The phased run end to end, without QEMU, Windows, root or GitHub.

    python3 -B test_phases.py        (run by ci/lint.sh; a few seconds)

Every phase is a separate process (`test_phases.py --drive CASE.json PHASE`), as in the
workflow, so the state file's round trip between invocations is real. In that process
ci/experiment.py runs unchanged except for stand-ins put in its place:

  Machine       a fake virtual machine whose agent says hello (or not) and answers facts
  sh, tool      fake commands and a fake launcher (attach, detach, vars, esp-backup, ...)
  cleanup       the real ci/cleanup.py over fake `losetup`/`dmsetup` output and a fake /proc
  heartbeat     the real ci/heartbeat.py against a fake GitHub that records every request
  time.sleep    returns at once

Also checked: the workflow agrees with experiment.py (phase order, step limits, the
budget tables, an upload after every phase behind the guard, the token only where it is
needed), and ci/preflight.py's QEMU starts and heartbeat check with stand-ins.
"""

from __future__ import annotations

import contextlib
import io
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

CI = pathlib.Path(__file__).resolve().parent
ROOT = CI.parents[3]
WORKFLOW = ROOT / ".github" / "workflows" / "exp-dualrun.yml"
sys.path.insert(0, str(CI))
sys.path.insert(0, str(CI.parent))
sys.dont_write_bytecode = True

TOKEN = "ghs_FAKEtoken0123456789"
FACTS_DRIVERS = ["stornvme", "storahci", "volmgr", "disk", "ntfs"]
ESP = {"index": 1, "role": "esp", "part_guid": "51234fca-8b4b-4ef7-a7ae-ea2e8c892c2f", "first_lba": 2048, "sectors": 204800}
DEVICES = [{"id": f"PCI\\VEN_1B36&DEV_00{n:02d}\\3&1", "class": "System", "name": f"device {n}", "present": n % 7 != 0}
           for n in range(1, 31)]
FIXTURES = CI / "fixtures" / "run-48619184277-end-records.json"


def make_store(size: int = 64 * 1024) -> bytes:
    """An empty edk2 variable store (authenticated format) as dualrunlib/ovmfvars.py reads it, with the
    stand-in PC's entries as run 48619184277 found them after the installation: 0000 UiApp, 0002 the disk,
    0003 Windows Boot Manager, in that BootOrder (0003, 0002, 0000)."""
    from dualrunlib import ovmfvars
    data = bytearray(b"\xff" * size)
    data[0:16] = ovmfvars.AUTH_STORE.bytes_le
    data[16:20] = size.to_bytes(4, "little")
    data[20], data[21] = 0x5A, 0xFE
    data[22:28] = b"\0" * 6
    option = ovmfvars.load_option
    ovmfvars.set_variable(data, "Boot0000", option("UiApp", 1, ESP["part_guid"], 1, 1, "\\ui"))
    ovmfvars.set_variable(data, "Boot0002", option("UEFI QEMU NVMe Ctrl PCNVME0001 1", 1, ESP["part_guid"], 1, 1, "\\x"))
    ovmfvars.set_variable(data, "Boot0003", option("Windows Boot Manager", ESP["index"], ESP["part_guid"],
                                                   ESP["first_lba"], ESP["sectors"]))
    ovmfvars.set_variable(data, "BootOrder", bytes([3, 0, 2, 0, 0, 0]))
    return bytes(data)
BASE_EPOCH = 1796860800          # 2026-12-10T00:00:00Z: the stand-in machines' Windows start 600 s apart


# ---------------------------------------------------------------------------------------------
# The driver: one phase in this process, with stand-ins. Called as a subprocess by the tests.
# ---------------------------------------------------------------------------------------------

def drive(case_path: str, phase: str) -> int:
    case = json.loads(pathlib.Path(case_path).read_text())
    tmp = pathlib.Path(case["tmp"])
    work, out, fakeproc = tmp / "work", tmp / "work" / "out", tmp / "proc"
    knobs = case.get("knobs", {})
    os.environ.update({"GITHUB_TOKEN": TOKEN, "GITHUB_REPOSITORY": "owner/repo", "GITHUB_SHA": "abc123",
                       "GITHUB_API_URL": "https://api.example.test", "GITHUB_OUTPUT": str(tmp / f"output-{phase}"),
                       "GITHUB_RUN_ID": "1", "DISPATCHED_BY": "tester"})

    import cleanup as cleanup_mod
    import experiment
    import guestscripts as gs
    import heartbeat

    def record(name: str, value) -> None:
        with open(tmp / f"{name}.jsonl", "a") as handle:
            handle.write(json.dumps(value, default=str) + "\n")

    def lines(name: str) -> list:
        path = tmp / f"{name}.jsonl"
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def iso(epoch: float) -> str:
        return time.strftime("%Y-%m-%dT%H:%M:%S.5000000Z", time.gmtime(epoch))

    # How the stand-in Windows left its disk: "none" after a full shutdown, "hibernated" after Fast Startup
    # (a hybrid shutdown, or the power button of the stand-in PC, which offers S4) or hibernation.
    disk_state = tmp / "disk-state"

    def left(state: str) -> None:
        disk_state.write_text(state)

    def windows_state() -> str:
        return disk_state.read_text() if disk_state.exists() else "none"

    def saved(machine, kind: str) -> None:
        """A saved session: what the next start of the stand-in PC resumes from, and Windows' boot time in it."""
        left("hibernated")
        (tmp / "saved-session").write_text(json.dumps({"type": kind, "boot": machine.windows_boot}))

    # -- GitHub ------------------------------------------------------------------------------
    class Response(io.BytesIO):
        def __enter__(self):
            return self

        def __exit__(self, *exc):
            return False

    class FakeGitHub:
        def open(self, request, timeout=None):
            record("api", {"method": request.get_method(), "url": request.full_url,
                           "body": json.loads(request.data.decode()), "auth": request.get_header("Authorization")})
            return Response(json.dumps({"id": 4242}).encode() if request.get_method() == "POST" else b"{}")

    heartbeat.OPENER = FakeGitHub()
    heartbeat.RUN = lambda argv, **kw: subprocess.CompletedProcess(argv, 0, "[  1.000000] booted\n", "")

    # -- commands ----------------------------------------------------------------------------
    def fake_sh(*argv, check=True, timeout=None, env=None, stdin=None):
        argv = list(argv)
        record("sh", argv)
        stdout = ""
        if argv[0] == "truncate":
            with open(argv[-1], "wb") as handle:
                handle.truncate(64 * 1024 * 1024)
        elif argv[0] == "xorriso":
            pathlib.Path(argv[argv.index("-o") + 1]).write_bytes(b"answer medium stand-in\n")
        elif argv[0] == "sgdisk" and "-n" in argv:
            (tmp / "partitioned").write_text("yes")
        elif argv[0] == "sgdisk":
            stdout = "Number  Start (sector)    End (sector)  Size       Code  Name\n" \
                     "   1            2048          206847   100.0 MiB   EF00  EFI system partition\n"
            if (tmp / "partitioned").exists():
                stdout += "   5          206848          239615   16.0 MiB    8304  TUR\n"
        elif argv[:3] == ["sudo", "losetup", "--find"]:
            stdout = "/dev/loop3\n"
        elif argv[:2] == ["qemu-system-x86_64", "--version"]:
            stdout = "QEMU emulator version 8.2.2 (stand-in)\n"
        elif argv[:2] == ["qemu-system-x86_64", "-device"]:
            stdout = 'name "nvme", bus PCI\nname "hv-balloon", bus vmbus\nname "vmbus-bridge"\nname "tpm-crb"\n'
        elif argv[:3] == ["sudo", "dmsetup", "targets"]:
            stdout = "linear v1\nzero v1\n"
        return subprocess.CompletedProcess(argv, 0, stdout, "")

    view = "tur-dualrun-0123456789ab"

    def fake_tool(*argv, root=True, env_extra=None):
        argv = list(argv)
        record("tool", argv)
        verb = argv[0]
        if verb == "attach":
            mode = argv[argv.index("--mode") + 1]
            if mode == "direct" and knobs.get("refuse_direct"):
                return 3, {"refusals": [{"code": "TUR-DUALRUN-011"}], "error": "refused"}, ""
            state = work / "store" / view
            state.mkdir(parents=True, exist_ok=True)
            (state / "session.json").write_text(json.dumps({"esp": {k: ESP[k] for k in ("index", "part_guid",
                                                                                      "first_lba", "sectors")}}))
            return 0, {"device": f"/dev/mapper/{view}", "node": "/dev/dm-0", "state": str(state), "mode": mode,
                       "give": [3], "hide": [5], "hidden_as": "zero", "notes": []}, ""
        volume = {"index": 3, "role": "windows-data", "content": {"kind": "ntfs", "label": "Windows", "ntfs": {
            "dirty": False, "journal_clean": True, "hibernation": windows_state()}}}
        if verb == "detach":
            dropped = knobs.get("dropped", {"counted_by": "dm-stats", "writes": 0, "sectors": 0, "areas": [], "errors": []})
            return 0, {"after": {"partitions": [volume]}, "dropped_writes": dropped,
                       "partition_table": {"guest_changed_its_copy": False}}, ""
        if verb == "inspect":
            esp = dict(ESP, esp={"bcd": {"resume_pending": windows_state() == "hibernated"}})
            return 0, {"partitions": [esp, volume]}, ""
        if verb == "check":
            if windows_state() == "hibernated":
                return 3, {"decision": {"refusals": [{"code": "TUR-DUALRUN-010"}], "notes": []}}, ""
            return 0, {"decision": {"refusals": [], "notes": ["clean"]}}, ""
        if verb == "vars" and "--mirror-from" in argv:
            # Report 5.19, arm A: the REAL launcher (tur-dualrun vars --mirror-from), on the real-format stores.
            if knobs.get("mirror_fails"):
                return 1, {"error": "VarsError: no Windows entry in BootOrder (stand-in)"}, "refused"
            if "--template" not in argv:
                argv += ["--template", str(blank)]
            done = subprocess.run([sys.executable, "-B", str(CI.parent / "tur-dualrun"), *argv], capture_output=True,
                                  text=True, timeout=60)
            try:
                value = json.loads(done.stdout)
            except ValueError:
                value = {"unparsed": done.stdout[-300:]}
            return done.returncode, value, done.stderr
        if verb == "vars":
            # As the launcher's `vars`: the template with the guest's entry first.
            data = bytearray(blank.read_bytes())
            number = experiment.ovmfvars.add_windows_entry(data, ESP["index"], ESP["part_guid"], ESP["first_lba"],
                                                           ESP["sectors"])
            pathlib.Path(argv[argv.index("--out") + 1]).write_bytes(data)
            return 0, {"entry": number}, ""
        if verb == "esp-backup":
            dest = pathlib.Path(argv[argv.index("--dest") + 1])
            dest.mkdir(parents=True, exist_ok=True)
            if "--keep" in argv:
                # BOOTSTAT.DAT as the launcher copies it: 64 KiB, mostly zeros, a few bytes per start.
                kept = dest / "files" / argv[argv.index("--keep") + 1]
                kept.parent.mkdir(parents=True, exist_ok=True)
                status = bytearray(65536)
                status[0:4] = b"\x02\x00\x00\x00"
                status[0x800:0x804] = len(lines("machines")).to_bytes(4, "little")
                kept.write_bytes(bytes(status))
            files = {"EFI/Microsoft/Boot/bootmgfw.efi": {"sha256": "aa", "bytes": 1},
                     "EFI/Microsoft/Boot/BCD": {"sha256": "bb", "bytes": 1}}
            # The boot configuration changes once this machine has run (and stays changed).
            if knobs.get("esp_change_after") in [m["name"] for m in lines("machines")]:
                files["EFI/Microsoft/Boot/BCD"] = {"sha256": "cc", "bytes": 1}
            record("esp_reads", {"phase": phase, "live": len(experiment.winvm.LIVE)})
            # The boot configuration as the launcher lists it (dualrunlib/bcd.listing); one object more once
            # the knob's machine has run (Windows' copy of a firmware entry).
            fw = "{a5a30fa2-3d06-4e9f-b5f4-a01df9d1fcba}"
            objects = {fw: {"type": "10100001", "type_name": "firmware boot manager", "description": "Firmware Boot Manager"},
                       "{9dea862c-5cdd-4e70-acc1-f32b344d4795}": {"type": "10100002", "type_name": "Windows boot manager",
                                                                  "description": "Windows Boot Manager"}}
            order = ["{9dea862c-5cdd-4e70-acc1-f32b344d4795}"]
            if knobs.get("bcd_object_after") in [m["name"] for m in lines("machines")]:
                objects["{11111111-0000-0000-0000-000000000001}"] = {"type": "101fffff", "type_name": None,
                                                                      "description": "Windows Boot Manager"}
                order.insert(0, "{11111111-0000-0000-0000-000000000001}")
            bcd = {"objects": objects, "firmware_display_order": order, "bootmgr_display_order": [], "hive_sequence": [2, 2]}
            (dest / "manifest.json").write_text(json.dumps({"files": files, "bcd": bcd}))
            return 0, {}, ""
        if verb in ("discard", "commit"):
            return 0, {"committed": verb == "commit", "after": {}}, ""
        return 0, {}, ""

    # -- the virtual machine -----------------------------------------------------------------
    class FakeProcess:
        def __init__(self, machine):
            self.machine, self.pid = machine, 3999999

        def poll(self):
            return None if self.machine.alive_ else 0

    class FakeQmp:
        def __init__(self, machine):
            self.machine = machine

        def command(self, name, **arguments):
            if name == "system_powerdown":
                record("ends", {"machine": self.machine.name, "how": "power button"})
                if self.machine.name in knobs.get("power_button_ignored", []):
                    self.machine.stay = True
                    self.machine.alive_ = True
                else:
                    self.machine.stay = False
                    # The stand-in PC offers S4: with Fast Startup on its power button is a Fast Startup shutdown.
                    if self.machine.name.startswith("pc-") and not (tmp / "fast-startup-off").exists():
                        saved(self.machine, "0x1")
                    elif self.machine.writes_the_disk:
                        left("none")
            elif name == "human-monitor-command":           # ci/stallcpu.py (its own tests have the full form)
                record("monitor", {"machine": self.machine.name, "line": arguments["command-line"],
                                   "keys_before": len(lines("keys")), "ends_before": len(lines("ends"))})
                if arguments["command-line"] == "info registers -a":
                    return "CPU#1\nRIP=fffff80000123450 RFL=00000046 CPL=0 HLT=0\nXMM00=53656372657400\n"
            elif name == "query-cpus-fast":
                return [{"cpu-index": 1, "thread-id": 7}]
            return {"status": "running"}

        def close(self):
            pass

    class FakeAgent:
        def __init__(self, machine, second=False):
            self.machine, self.second = machine, second
            self.log = open(machine.out / ("serial2.log" if second else "serial.log"), "ab")

        def wait_hello(self, timeout, alive=lambda: True):
            if self.machine.hello_again:              # Windows started again instead of going down
                self.machine.hello_again = False
                return {"ev": "hello", "boot": iso(self.machine.boot + 300)}
            if not self.machine.alive_:               # QEMU has ended (a restart under -no-reboot)
                return None
            if self.machine.stay:
                return None
            if self.machine.name in knobs.get("stalled", []) and not getattr(self.machine, "poked", False):
                return None                          # resumed, but silent until a key press (run 48674813843)
            if self.machine.name in knobs.get("asked_only", []):
                return None                          # resumed: it says nothing until it is asked
            if self.machine.name in knobs.get("dead", []) + knobs.get("silent", []):
                return None                          # stalled for good; or running, the agent silent (51222898415)
            if self.machine.name in knobs.get("never_ready", []):
                self.machine.alive_ = False         # QEMU ends: the wait ends at once
                return None
            return {"ev": "hello", "boot": iso(self.machine.boot)}

        def ps(self, script, timeout=180, alive=None):
            m = self.machine
            if m.name in knobs.get("dead", []) + knobs.get("silent", []) and not self.second:
                return ""
            if self.second and script.strip() == "'alive'":
                return "alive\n"
            if script == gs.matrix_setup(False):
                (tmp / "fast-startup-off").write_text("yes")
                return "HiberbootEnabled before=1\nexit=0\nexit=0\nHiberbootEnabled=0\nHibernateEnabled=1\n"
            if script == gs.matrix_setup(True):
                (tmp / "fast-startup-off").unlink(missing_ok=True)
                return "HiberbootEnabled before=0\nexit=0\nexit=0\nHiberbootEnabled=1\nHibernateEnabled=1\n"
            if script == gs.AGENT_LOG:
                return "2026-12-10T00:00:00Z pid 1 started\n"
            if "HiberbootEnabled 1" in script:
                (tmp / "fast-startup-off").unlink(missing_ok=True)
            if script.strip() == "'alive'":
                return "alive\n" if (m.stay or m.name in knobs.get("asked_only", []) or getattr(m, "poked", False)) and m.alive_ else ""
            if script == gs.LOCK_SCREEN:
                return "logonui=1\n"
            if script.startswith("shutdown"):
                script = script.split(" 2>&1")[0]          # guestscripts.end_request around the command
                record("ends", {"machine": m.name, "how": script})
                if m.name in knobs.get("shutdown_ignored", []):
                    m.stay = True                           # the command runs and Windows stays up (5.16.1)
                    return "exit=0\n"
                if m.name in knobs.get("exit_before_answer", []):
                    m.alive_ = False                    # QEMU is gone before the agent could answer
                    m.exited_at = time.time()
                    left("none")
                    if alive is None or alive():
                        # As the real agent without a way to see the machine go: it waits out its timeout.
                        raise experiment.AgentError(f"no answer within {timeout:.0f} s")
                    raise experiment.AgentError(experiment.winvm.MACHINE_GONE)
                if m.name in knobs.get("shutdown_locked", []) and " /f " not in f" {script} ":
                    m.stay = True                           # as state-resume of run 48649937193
                    return ("exit=1271\nshutdown : The machine is locked and cannot be shut down without the force "
                            "option.(1271)\n")
                if m.name in knobs.get("restart_on_end", []) and not lines(f"restarted-on-end-{m.name}"):
                    record(f"restarted-on-end-{m.name}", True)
                    m.alive_, m.stay, m.reason, m.exited_at = False, False, "guest-reset", time.time()
                    return "exit=0\n"
                if m.name in knobs.get("restart_on_shutdown", []) + knobs.get("stop_error", []) and not m.restarted:
                    m.restarted, m.stay, m.hello_again = True, True, True
                    if m.name in knobs.get("stop_error", []):
                        record("stop-errors", {"t": iso(m.boot + 330), "report": f"report {m.name}",
                                               "bugcheck": "0x0000003b (0x00000000c0000096, 0xfffff806820c7f61, 0xfffff80614551900, 0x0)"})
                    return "ok\n"
                m.stay = False
                if not m.writes_the_disk:
                    pass                                # a protected session: its layer is thrown away
                elif "/hybrid" in script or "/h" in script.split():
                    saved(m, "0x1" if "/hybrid" in script else "0x2")
                else:
                    left("none")
                return "exit=0\n"
            return "ok\n"

        def json(self, script, timeout=180):
            m = self.machine
            if script == gs.FACTS:
                drivers = list(FACTS_DRIVERS)
                if knobs.get("driver_added") and m.name == "pc-native-final":
                    drivers.append("viostor")
                carried = m.cfg.get("identity", {}).get("uuid")
                devices = [dict(d) for d in DEVICES]
                for name, added in (knobs.get("device_added") or {}).items():
                    if name in [x["name"] for x in lines("machines")]:     # known from that start on
                        devices.append({"id": added, "class": "System", "name": "new", "present": m.name == name})
                m.facts_read = getattr(m, "facts_read", 0) + 1
                if m.facts_read > 1 and knobs.get("late_device"):              # a device that appears later
                    devices.append({"id": knobs["late_device"], "class": "System", "name": "late", "present": True})
                return {"caption": "Windows 11 Enterprise Evaluation", "version": "10.0.26300", "boot": iso(m.boot),
                        "boot_type": f"The boot type was {m.boot_type}.", "boot_drivers": drivers, "licence": {"status": "evaluation"}, "system_events": [],
                        "product": {"uuid": carried}, "power": {"sleep_states": "S0"}, "partitions": [],
                        "volumes": [], "disks": [], "devices_present": sum(d["present"] for d in devices),
                        "devices_known": len(devices), "devices": devices}
            if script == gs.BOOT_NOW:
                old = [] if m.boot_type == "0x0" else [{"t": iso(m.windows_boot + 3), "type": "0x0"}]
                return {"boot": iso(m.windows_boot), "now": iso(m.boot + 100),
                        "boot_types": [{"t": iso(m.boot + 3), "type": m.boot_type}] + old}
            if script == gs.STOP_ERRORS:
                found = lines("stop-errors")
                return {"now": iso(m.boot + 400), "restarts_after_stop_error": 1, "bugchecks": found, "reports": [],
                        "power": [{"t": iso(experiment.parse_utc(e["t"]) - 20), "code": "59", "parameters": ["3221225622"]} for e in found]
                        + [{"t": iso(m.boot + 5), "code": "0", "parameters": ["0"] * 4}]}
            if script == gs.END_REASONS:
                earlier = [{"t": x["t"], "p": "Kernel-Boot", "id": 27, "m": f"The boot type was {x['type']}."}
                           for x in lines("boot-types") if x["name"] != m.name] if phase == "resume-matrix" else []
                resumed = bool(earlier) and not earlier[-1]["m"].endswith("0x0.")     # then it logged no new start
                return {"boot": iso(m.boot), "events": earlier + [e for e in [
                    {"t": iso(m.boot + 3), "p": "Kernel-Boot", "id": 27, "m": f"The boot type was {m.boot_type}."},
                    {"t": iso(m.boot - 650), "p": "Kernel-General", "id": 12, "m": "The operating system started"},
                    {"t": iso(m.boot - 100), "p": "User32", "id": 1074,
                     "m": "The process C:\\Windows\\system32\\shutdown.exe has initiated the power off of computer "
                          "DUALRUN-PC on behalf of user DUALRUN-PC\\tester. Shutdown Type: power off"},
                    {"t": iso(m.boot - 90), "p": "EventLog", "id": 6006, "m": "The Event log service was stopped."},
                    {"t": iso(m.boot + 2), "p": "Kernel-General", "id": 12, "m": "The operating system started"}]
                    if not (resumed and e["t"] == iso(m.boot - 650))]}
            if script == gs.PENDING_RESTART:
                return {"servicing_reboot_pending": True, "pending_file_renames": 2}
            if script == gs.BOOT_TIMES:
                with open(tmp / "boot-records.jsonl", "a") as handle:     # Windows wrote one for this start
                    handle.write(json.dumps({"time": iso(m.boot + 110), "boot_ms": "50000"}) + "\n")
                return list(reversed(lines("boot-records")))
            if script == gs.DISK_CHECK:
                return {"dirty": False, "scan": "no errors"}
            if script == gs.DOC_HASHES:
                return {"count": 3}
            if "Get-Process shutdown, LogonUI" in script:              # guestscripts.shutdown_records
                return {"events": [], "processes": [], "now": iso(time.time())}
            return {"ok": True}

        def close(self):
            pass

    class FakeMachine:
        def __init__(self, name, cfg, out_dir, run_dir, tpm_dir=None):
            out_dir.mkdir(parents=True, exist_ok=True)
            run_dir.mkdir(parents=True, exist_ok=True)
            self.name, self.cfg, self.out, self.run, self.tpm_dir = name, dict(cfg), out_dir, run_dir, tpm_dir
            self.cfg["name"] = name
            self.alive_ = False
            self.process = None
            self.qmp = None
            self.agent = FakeAgent(self)
            self.agent2 = FakeAgent(self, second=True) if self.cfg.get("second_channel") and name in knobs.get(
                "second_answers", []) else None
            self.started = 0.0
            self.hyperv_used = None
            self.oom = None
            self.exited_at = None
            self.stay = self.hello_again = self.restarted = False
            self.reason = None
            self.firmware_text = "stand-in screen text"
            self.shots = 0
            self.boot = self.windows_boot = BASE_EPOCH
            self.boot_type = "0x0"
            self.writes_the_disk = self.cfg["disk"]["format"] == "raw"       # else a layer that is thrown away

        def start(self):
            if self.name in knobs.get("crash_on_start", []):
                raise ZeroDivisionError("a harness bug, on purpose")
            if self.name in knobs.get("refuse_start", []):
                raise RuntimeError("QEMU did not start: hv-tlbflush: not supported (stand-in)")
            flags = experiment.qemu.HYPERV_SETS[0] if self.cfg.get("hyperv_auto") else self.cfg.get("hyperv", [])
            self.hyperv_used = flags
            if not flags:
                self.cfg["balloon"] = False
            self.alive_, self.started, self.qmp = True, time.time(), FakeQmp(self)
            self.process = FakeProcess(self)
            self.oom = {"asked": 500, "read_back": 500, "ok": True, "nice": 10, "process_name": "qemu-system-x86",
                        "nice_at_popen": {"nice": 0, "process_name": "nice"}, "nice_ok": True}
            self.boot = self.windows_boot = BASE_EPOCH + 600 * len(lines("machines"))
            if self.writes_the_disk and windows_state() == "hibernated":
                if self.name not in knobs.get("fresh", []) + knobs.get("dead", []):
                    session = json.loads((tmp / "saved-session").read_text())
                    self.boot_type, self.windows_boot = session["type"], session["boot"]
                if self.name in knobs.get("fresh", []):
                    left("invalidated")
            if self.name not in knobs.get("dead", []) + knobs.get("logs_nothing", []):
                record("boot-types", {"name": self.name, "type": self.boot_type, "t": iso(self.boot + 3)})
            if self.name in knobs.get("die_on_start", []):
                os._exit(1)                                 # the step is stopped from outside: no cleanup at all
            # Windows writes into the firmware variables it starts with (OVMF's counter, at least), with the
            # real writer on the real format (make_store).
            ov = experiment.ovmfvars
            store = pathlib.Path(self.cfg["vars"])
            data = bytearray(store.read_bytes())
            started_before = sum(1 for x in lines("machines") if x["name"] == self.name)
            restarts_here = started_before < (knobs.get("restart_in_guest") or {}).get(self.name, 0)
            # Every start's store as QEMU got it and as it left it (the restart tests compare them).
            (tmp / f"store-{self.name}-{started_before}-start.fd").write_bytes(bytes(data))
            # As OVMF: BootNext is deleted and its entry started; without it, BootOrder's first. The firmware's
            # line is what the stand-in screen shows (the early samples read it). `reset_before_boot_next`: the
            # firmware resets the machine before it reaches BootNext (nothing written).
            early_reset = restarts_here and self.name in knobs.get("reset_before_boot_next", [])
            loaded = None if early_reset else ov.boot_next(bytes(data))
            if early_reset:
                pass
            elif loaded is not None:
                for v in ov.variables(bytes(data)):
                    if v["valid"] and v["name"] == "BootNext":
                        data[v["offset"] + 2] &= ov.VAR_DELETED
                loaded = f"{loaded:04X}"
            else:
                order = ov.boot_entries(bytes(data))["boot_order"]
                loaded = order[0] if order else None
            if loaded:
                description = ov.boot_entries(bytes(data))["entries"].get(loaded, {}).get("description")
                self.firmware_text = (f"BdsDxe: loading Boot{loaded} \u201c{description}\u201d from HD (1,GPT,"
                                      f"{ESP['part_guid'].upper()} 0x800.0x32000) /\\EFI\\Microsoft\\Boot\\bootmgfu.efi")
            count = ov.current(data).get("MTC", b"\0")[0]
            if not early_reset:
                ov.set_variable(data, "MTC", bytes([count + 1]))
            if self.name in knobs.get("windows_entry_first", []):
                # As native-2 of run 48619184277: a further "Windows Boot Manager", first in BootOrder.
                ov.add_windows_entry(data, ESP["index"], ESP["part_guid"], ESP["first_lba"], ESP["sectors"],
                                     description="Windows Boot Manager")
            if self.name in knobs.get("fill_store", []):
                try:
                    for n in range(10000):
                        ov.set_variable(data, f"FILL{n}", b"\0" * 256)
                except ov.VarsError:
                    pass
            store.write_bytes(data)
            (tmp / f"store-{self.name}-{started_before}-end.fd").write_bytes(bytes(data))
            experiment.winvm.LIVE.append(self)
            record("machines", {"phase": phase, "name": self.name, "second_port": bool(self.cfg.get("second_channel")), "no_reboot": bool(self.cfg.get("no_reboot")), "cpus": self.cfg.get("cpus"),
                                "memory_mb": self.cfg.get("memory_mb"), "hyperv": flags, "cpu_extra": self.cfg.get("cpu_extra"),
                                "hyperv_auto": bool(self.cfg.get("hyperv_auto")), "balloon": bool(self.cfg.get("balloon")),
                                "disk": self.cfg["disk"], "uuid": (self.cfg.get("identity") or {}).get("uuid"),
                                "tpm": str(self.tpm_dir) if self.tpm_dir else None,
                                "mac": (self.cfg.get("net") or {}).get("mac")})
            if restarts_here:
                # The guest asks for a restart before TUR's agent speaks: under -no-reboot QEMU ends.
                self.alive_, self.reason, self.exited_at = False, "guest-reset", time.time()
                experiment.winvm.LIVE.remove(self)

        def exit_reason(self):
            return None if self.alive_ else self.reason

        def exit_event(self):
            return None if self.alive_ or self.reason is None else {"guest": True, "reason": self.reason}

        def alive(self):
            return self.alive_

        def wait_exit(self, timeout):
            if self.stay:
                return False
            if self.alive_:
                self.exited_at = time.time()
                self.reason = "guest-shutdown"
            self.alive_ = False
            self._after_exit()
            return True

        def kill(self):
            if self.alive_:
                self.exited_at = time.time()
                record("ends", {"machine": self.name, "how": "kill"})
            self.alive_ = False
            self.stay = False
            self._after_exit()

        def _after_exit(self):
            if self in experiment.winvm.LIVE:
                experiment.winvm.LIVE.remove(self)
            self.qmp = None

        def screenshot(self, tag, keep=True):
            record("screens", {"machine": self.name, "tag": tag})
            silent = self.name in knobs.get("silent", [])
            if silent or self.name in knobs.get("dead", []) + knobs.get("stalled", []):
                # A picture: always the same for a stalled start, another at every look where Windows' clock goes on.
                self.shots += 1
                picture = self.out / f"screen-{self.shots:03d}-{tag}.png"
                picture.write_text(f"picture {self.shots if silent else 0}")
                return picture, "a desktop" if silent else self.firmware_text
            return None, (knobs.get("screen_text") or {}).get(self.name, self.firmware_text)

        def key(self, name):
            self.poked = True                       # a key press wakes a `stalled` stand-in (report 5.22)
            record("keys", {"machine": self.name, "key": name})

        def seconds(self):
            return round(time.time() - self.started, 1)

        def rss_mb(self):
            return 100.0

        def cpu_seconds(self):
            return 1.0

    # -- cleanup over fake listings and a fake /proc ------------------------------------------
    def cleanup_run(argv, **kwargs):
        record("cleanup", list(argv))
        tail = argv[argv.index("sudo") + 2:] if "sudo" in argv else list(argv)
        if tail[:2] == ["dmsetup", "ls"]:
            return subprocess.CompletedProcess(argv, 0, f"{view}\t(253:2)\nubuntu--vg-root\t(253:0)\n", "")
        if tail[:2] == ["losetup", "--list"]:
            return subprocess.CompletedProcess(argv, 0, f"/dev/loop0 /var/lib/snapd/snaps/core.snap\n"
                                                         f"/dev/loop3 {work}/vm/windows.img\n", "")
        return subprocess.CompletedProcess(argv, 0, "", "")

    real_clean = cleanup_mod.clean
    cleanup_mod.RUN = cleanup_run
    cleanup_mod.clean = lambda w, **kw: real_clean(w, proc=fakeproc, **dict({"wait_s": 0.5}, **kw))

    def fake_kill(pid, sig):
        record("killed", pid)
        shutil.rmtree(fakeproc / str(pid), ignore_errors=True)

    cleanup_mod.os.kill = fake_kill
    cleanup_mod.os.killpg = fake_kill
    cleanup_mod.os.getpgid = lambda pid: pid if pid else 1

    # -- the rest ----------------------------------------------------------------------------
    blank = tmp / "firmware-vars.fd"
    enrolled = tmp / "firmware-vars-ms.fd"
    for path in (blank, enrolled):
        if not path.exists():
            path.write_bytes(make_store())
    experiment.qemu.firmware = lambda: {"code": str(tmp / "code.fd"), "vars_blank": str(blank),
                                        "vars_enrolled": str(enrolled) if knobs.get("enrolled", True) else None}
    experiment.sh = fake_sh
    experiment.tool = fake_tool
    experiment.Machine = FakeMachine
    experiment.POWER_BUTTON_WAIT_S = 0.5           # the stand-in's ignored power button: half a second, not two minutes

    # The firmware variable stores are real edk2 stores (make_store), changed by the launcher's own writer.
    experiment.END_SIGN_AFTER_S = 0.5              # an end request without effect: half a second, not two minutes
    experiment.POWER_BUTTON_AFTER_REQUEST_S = 0.5
    experiment.watchdog.STALL_WINDOW_S = 0.1
    experiment.NO_AGENT_BUTTON_S = 1
    experiment.SECOND_CHANNEL_AFTER_S = -1
    experiment.RESUME_FIRST_ASK_S = knobs.get("first_ask", experiment.RESUME_FIRST_ASK_S)
    experiment.CLOCK_RETURN_WAIT_S = 0.5
    experiment.CLOCK_BUTTON_S = 1
    experiment.CLOCK_TOTAL_MINUTES = knobs.get("clock_total", experiment.CLOCK_TOTAL_MINUTES)

    def fake_clock_sample(machine):                # 5 s and, without the Hyper-V timers, 5,000 interrupts further at every look
        machine.clock_looks = getattr(machine, "clock_looks", 0) + 1
        ticks = 0 if machine.cfg.get("hyperv") else 1000
        return {"at_s": 5.0 * machine.clock_looks, "lines": {"0": 5 * ticks * machine.clock_looks + 1, "4": 9}, "pins": []}

    experiment.stallcpu.clock_sample = fake_clock_sample
    if knobs.get("agent_log"):
        gs_log = knobs["agent_log"]
        original_ps = FakeAgent.ps
        FakeAgent.ps = lambda self, script, *a, **k: gs_log if script == gs.AGENT_LOG else original_ps(self, script, *a, **k)
    experiment.MATRIX_WAIT_S = knobs.get("matrix_wait", experiment.MATRIX_WAIT_S)
    experiment.NATIVE_TIMEOUT_S = knobs.get("native_wait", experiment.NATIVE_TIMEOUT_S)
    experiment.MATRIX_TOTAL_MINUTES = knobs.get("matrix_total", experiment.MATRIX_TOTAL_MINUTES)
    experiment.SEPARATING_WAIT_S = knobs.get("separating_wait", experiment.SEPARATING_WAIT_S)
    if knobs.get("end_timeout"):                   # end()'s own limit for a request through the agent (420 s)
        experiment.Experiment.end.__defaults__ = ("shutdown", knobs["end_timeout"])
    time.sleep = lambda seconds: None
    # It presses a key for 60 s of wall-clock time; with no sleep between presses that is a busy minute.
    experiment.Experiment.press_boot_key = lambda self, machine, seconds=60: record("keys", machine.name)

    args = ["--phase", phase, "--work", str(work), "--iso", str(work / "media" / "windows.iso"), "--out", str(out),
            "--budget-minutes", str(case.get("budget", 300)), "--install-minutes", "75"]
    if case.get("matrix"):
        args += ["--matrix-attempts", str(case["matrix"][0]), "--matrix-first", case["matrix"][1],
                 "--matrix-history", case["matrix"][2]]
    if case.get("clock"):
        args += ["--clock-conditions", case["clock"]]
    if case.get("job_started"):
        args += ["--job-started", str(case["job_started"]), "--job-minutes", str(case["job_minutes"])]
    return experiment.main(args)


# ---------------------------------------------------------------------------------------------
# The tests
# ---------------------------------------------------------------------------------------------

class Run:
    """One job's worth of phases in a temporary directory."""

    def __init__(self, knobs: dict | None = None, **case):
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="phases-test-"))
        (self.tmp / "proc").mkdir()
        (self.tmp / "proc" / "mounts").write_text("/dev/sda1 / ext4 rw 0 0\n")
        self.work, self.out = self.tmp / "work", self.tmp / "work" / "out"
        self.case = dict(case, tmp=str(self.tmp), knobs=knobs or {})
        self.write_case()
        self.stdout = ""

    def write_case(self):
        (self.tmp / "case.json").write_text(json.dumps(self.case))

    def phase(self, name: str) -> int:
        done = subprocess.run([sys.executable, "-B", __file__, "--drive", str(self.tmp / "case.json"), name],
                              capture_output=True, text=True, timeout=120, cwd=self.tmp)
        self.stdout += done.stdout + done.stderr
        if done.returncode not in (0, 1) or "Traceback" in done.stderr and done.returncode == 0:
            raise AssertionError(f"phase {name}: exit {done.returncode}\n{done.stdout[-3000:]}\n{done.stderr[-3000:]}")
        return done.returncode

    def results(self) -> dict:
        return json.loads((self.out / "results.json").read_text())

    def state(self) -> dict:
        return json.loads((self.work / "vm" / "state.json").read_text())

    def lines(self, name: str) -> list:
        path = self.tmp / f"{name}.jsonl"
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def outputs(self, phase: str) -> dict:
        path = self.tmp / f"output-{phase}"
        return dict(line.split("=", 1) for line in path.read_text().split()) if path.exists() else {}

    def remove(self):
        shutil.rmtree(self.tmp, ignore_errors=True)


class Phased(unittest.TestCase):
    def make(self, knobs=None, **case) -> Run:
        run = Run(knobs, **case)
        self.addCleanup(run.remove)
        return run

    def assert_no_secrets(self, run: Run) -> None:
        password = run.state()["password"]
        self.assertGreaterEqual(len(password), 14)
        leaks = [str(p) for p in run.out.rglob("*") if p.is_file() and
                 (password in p.read_text(errors="replace") or TOKEN in p.read_text(errors="replace"))]
        self.assertEqual(leaks, [])
        self.assertNotIn(password, run.stdout)
        self.assertNotIn(TOKEN, run.stdout)
        api = run.lines("api")
        self.assertNotIn(password, json.dumps(api))
        self.assertNotIn(TOKEN, json.dumps([r["body"] for r in api]))
        self.assertNotIn(password, json.dumps(run.state().get("heartbeat_history")))

    def test_all_phases_in_order(self):
        import experiment
        run = self.make()
        # Every phase but the separating run's own (test_separating_run): arm A, then the three measured before.
        names = [p for p in experiment.PHASES if p not in ("states-a", "swap", "states-b", "locked-guest",
                                                             "resume-matrix")]
        codes = {name: run.phase(name) for name in names}
        self.assertEqual(set(codes.values()), {0}, run.stdout[-3000:])
        results, state = run.results(), run.state()
        self.assertEqual(list(results["phases"]), names)
        self.assertEqual({p["status"] for p in results["phases"].values()}, {"ran"}, results["phases"])
        # Every phase has its parts, all done; `states` has one per step, and the locked guest.
        self.assertEqual({(p["asked"], p["result"]) for r in results["phases"].values() for p in r["parts"]}, {(True, "done")})
        self.assertEqual([p["name"] for p in results["phases"]["states"]["parts"]], experiment.STATES_PARTS + ["locked-guest"])
        self.assertEqual([p["name"] for p in results["phases"]["trip-1"]["parts"]], ["trip-1"])
        # Cumulative: every phase's sessions are there, from separate processes, in order.
        tags = [s["tag"] for s in results["sessions"]]
        trips = ["guest-1", "native-1", "guest-2", "native-2", "guest-3", "native-3", "guest-4", "native-4",
                 "guest-5", "native-5"]
        self.assertEqual(tags[:4 + len(trips)], ["install", "native-0", "native-0b", "native-0c"] + trips)
        for tag in ("state-prepare", "state-fast", "state-fast-anyway", "state-after-fast", "state-resume",
                    "state-locked-guest", "native-final", "guest-hv-basic", "guest-hv-full", "on-ahci",
                    "secure-boot-enforced"):
            self.assertIn(tag, tags)
        self.assertEqual(results["meta"]["run"], "1")
        # The state file carried what the later phases need.
        self.assertTrue(state["installed"])
        self.assertEqual(state["baseline_boot_drivers"], FACTS_DRIVERS)
        self.assertIn("EFI/Microsoft/Boot/BCD", state["esp_before"])
        self.assertEqual(state["tur_partition"]["bytes"], 16 * 1024 * 1024)
        self.assertEqual(state["hyperv_works"], {"basic": True, "full": True})
        self.assertEqual(state["check_run_id"], 4242)
        self.assertNotIn("trips_stopped", state)
        self.assertEqual(oct((run.work / "vm" / "state.json").stat().st_mode & 0o777), "0o600")
        final = results["scenarios"]["final"]
        self.assertTrue(final["boot_drivers_same_as_before_any_guest_session"])
        self.assertEqual(final["boot_partition_files"]["changed"], [])
        self.assertIs(final["boot_partition_files"]["compared"], True)
        self.assertTrue(final["tur_partition_unchanged"])
        self.assertEqual(results["scenarios"]["controller"]["hyperv_chosen"], "full")

        # The five trips as registered: identity, TPM, enlightenments, how the guest was closed, direct mode.
        machines = {m["name"]: m for m in run.lines("machines")}
        order = [m["name"] for m in run.lines("machines")]
        sets = experiment.qemu.HYPERV_SETS
        # The registration (report section 5.1), written out here rather than read from experiment.py.
        registered = {1: ("generic", "guest"), 2: ("generic", "guest"), 3: ("carried", "guest"),
                      4: ("carried", "guest"), 5: ("carried", "none")}
        self.assertEqual(experiment.TRIP_PLAN, registered)
        for number in range(1, 6):
            guest, native = machines[f"guest-guest-{number}"], machines[f"pc-native-{number}"]
            self.assertLess(order.index(f"guest-guest-{number}"), order.index(f"pc-native-{number}"))
            identity, tpm = registered[number]
            self.assertEqual(guest["uuid"], experiment.PC_IDENTITY["uuid"] if identity == "carried"
                             else experiment.GUEST_IDENTITY["uuid"], number)
            self.assertEqual(guest["disk"]["serial"], experiment.PC_DISK_SERIAL if identity == "carried"
                             else experiment.GUEST_DISK_SERIAL, number)
            self.assertEqual(guest["tpm"] is None, tpm == "none", number)
            self.assertEqual(guest["disk"]["format"], "raw", number)                  # direct
            self.assertEqual((guest["hyperv"], guest["balloon"]), ([], False) if number == 1 else (sets[0], True), number)
            self.assertEqual((native["cpus"], native["memory_mb"], native["hyperv"], native["uuid"]),
                             (experiment.PC_CPUS, experiment.PC_MEMORY_MB, [], experiment.PC_IDENTITY["uuid"]))
            trip = results["scenarios"][f"trip-{number}"]
            self.assertEqual((trip["identity"], trip["tpm"]), (identity, tpm))
            self.assertFalse(trip["h1"]["kill_criterion_met"])
            self.assertEqual(trip["guest"]["detach"]["dropped_writes"]["sectors"], 0)       # kept, not thrown away
            self.assertEqual(trip["guest"]["previous_end"]["verdict"], "clean, asked: power off")
            self.assertEqual(trip["native"]["boot_drivers_same_as_baseline"], True)
        ends = [(e["machine"], e["how"]) for e in run.lines("ends") if re.fullmatch(r"guest-guest-\d", e["machine"])]
        self.assertEqual(ends, [("guest-guest-1", "shutdown /s /t 0"), ("guest-guest-2", "power button"),
                                ("guest-guest-3", "shutdown /s /t 0"), ("guest-guest-4", "power button"),
                                ("guest-guest-5", "shutdown /s /t 0")])
        # The other configurations, exactly the set each phase asks for.
        for name, m in machines.items():
            if name.startswith("pc-"):
                self.assertEqual((m["cpus"], m["memory_mb"], m["hyperv"]),
                                 (experiment.PC_CPUS, experiment.PC_MEMORY_MB, []), name)
            else:
                self.assertEqual((m["cpus"], m["memory_mb"], m["hyperv_auto"]),
                                 (experiment.GUEST_CPUS, experiment.GUEST_MEMORY_MB, False), name)
        self.assertEqual((machines["guest-guest-hv-basic"]["hyperv"], machines["guest-guest-hv-basic"]["balloon"]),
                         (sets[1], False))
        self.assertEqual(machines["guest-guest-hv-basic"]["disk"]["format"], "qcow2")  # protected
        self.assertEqual((machines["guest-guest-hv-full"]["hyperv"], machines["guest-guest-hv-full"]["balloon"]),
                         (sets[0], True))
        self.assertEqual(machines["guest-on-ahci"]["hyperv"], sets[0])
        self.assertEqual(machines["guest-on-ahci"]["disk"]["controller"], "ahci")

        # Every start: QEMU's priority read after it started (with its name), Windows' record of the end before.
        for s in results["sessions"]:
            self.assertEqual(s["qemu_priority"]["process_name"], "qemu-system-x86", s["tag"])
            self.assertEqual(s["qemu_priority"]["nice"], 10, s["tag"])
            if s.get("facts"):
                self.assertIn("verdict", s["previous_end"], s["tag"])
                self.assertTrue((run.out / s["previous_end"]["file"]).exists())

        # states, against the stand-in's disk state: Fast Startup and hibernation refused, ends clean.
        states = results["scenarios"]["states"]
        self.assertEqual(states["after_full_shutdown"]["check"]["refusals"], [])
        self.assertTrue(states["fast_startup_refused"])
        self.assertTrue(states["hibernation_refused"])
        self.assertEqual(states["started_anyway_in_a_protected_session"]["discard"]["exit"], 0)
        self.assertTrue(states["ends_clean"])
        self.assertTrue(states["windows_shut_down_itself"])
        self.assertTrue(states["checklist_accepts_at_end"])
        self.assertNotIn("cleaning_start", states)
        self.assertEqual(final["follows"]["start"], "state-resume")
        self.assertFalse(final["follows_a_power_cut"])
        # Every start: the end request and its answer kept; the early screen samples; devices compared.
        for s in results["sessions"]:
            if s.get("end") == "shutdown" and s.get("kind") == "native":
                self.assertEqual(s["end_requests"][0], {"how": "shutdown", "at_s": 0.0, "exit": 0, "printed": ""}, s["tag"])
            if s.get("hello"):
                self.assertGreaterEqual(s["early_screens"]["samples"], 1, s["tag"])
                self.assertEqual(s["early_screens"]["repair_screens"], [], s["tag"])
                self.assertTrue((run.out / "sessions" / s["tag"] / "early-screens.jsonl").exists(), s["tag"])
        sessions = {s["tag"]: s for s in results["sessions"]}
        self.assertEqual(sessions["native-1"]["facts"]["devices_changes"]["present_since"], "native-0c")
        self.assertEqual(sessions["native-1"]["facts"]["devices_changes"]["known_since"], "guest-1")
        self.assertNotIn("pnp_events", sessions["native-1"]["facts"])
        for tag in ("native-0", "native-final"):
            self.assertEqual(sessions[tag]["facts_late"]["devices_changes"]["present_added"], [], tag)
            self.assertTrue((run.out / "facts" / f"{tag}-late.json").exists())
        self.assertEqual([e["how"] for e in run.lines("ends") if e["machine"] in ("pc-state-fast", "pc-state-after-fast")],
                         ["shutdown /s /hybrid /t 0", "shutdown /h"])

        # Boot state after every start, attributed to that start; the manifests in their own files only.
        snapshots = results["boot_state"]
        written = "TUR wrote the guest's variables (before guest-1)"
        # Report 5.19: the guest's store is rebuilt (and snapshotted as TUR wrote it) before EVERY guest start.
        per_trip = [x for n in range(1, 6) for x in (f"TUR wrote the guest's variables (before guest-{n})",
                                                    f"guest-{n}", f"native-{n}")]
        self.assertEqual([e["after"] for e in snapshots],
                         ["installation", "native-0", "tur-entry-written", "native-0b", "native-0c"] + per_trip
                         + ["state-prepare", "state-fast", "state-fast-anyway", "state-after-fast", "state-resume",
                            "state-locked-guest", "native-final", "guest-hv-basic", "guest-hv-full", "on-ahci",
                            "secure-boot-enforced"])
        by = {e["after"]: e for e in snapshots}
        self.assertEqual(by["native-0"]["since"], "installation")
        # The guest's variables as TUR wrote them are the reference for guest-1 (run 48619184277 had none): the
        # PC's entries and BootOrder (TUR's entry first), BootNext = Windows' entry.
        self.assertTrue(by[written]["guest_vars_only"])
        self.assertEqual(by[written]["guest_vars_boot"]["boot_order"], ["00D0", "0003", "0002", "0000"])
        self.assertEqual(by[written]["guest_vars_boot"]["boot_next"], "0003")
        self.assertEqual((by["guest-1"]["guest_vars_since"], by["guest-1"]["guest_vars_changed"]),
                         (written, ["BootNext", "MTC"]))     # the firmware spent BootNext; Windows counted
        # TUR's entry: written first by native0b, in place after every start that followed.
        self.assertEqual(by["tur-entry-written"]["pc_vars_changed"], ["Boot00D0", "BootOrder"])
        for after in ["tur-entry-written", "native-0b", "native-0c"] + trips + ["native-final"]:
            self.assertEqual({k: by[after]["tur_entry"][k] for k in ("number", "exists", "same_value", "position")},
                             {"number": "00D0", "exists": True, "same_value": True, "position": 0}, after)
        self.assertNotIn("tur_entry", by["native-0"])
        self.assertEqual(state["tur_entry"]["stage"], "in place for the trips")
        native0b = results["scenarios"]["native0b"]
        self.assertTrue(native0b["write"]["written"])
        self.assertEqual(native0b["write"]["boot_order_after"], ["00D0", "0003", "0002", "0000"])
        self.assertEqual(native0b["tur_entry_after"]["position"], 0)
        self.assertTrue(native0b["result"].startswith("written, Windows started by itself with it"))
        backup = pathlib.Path(state["tur_entry"]["backup"])
        self.assertEqual(backup.parent, run.work / "vm")      # on the runner only, never under OUT
        self.assertNotIn(b"Boot00D0".decode().encode("utf-16-le"), backup.read_bytes())
        self.assertEqual([p for p in run.out.rglob("*") if p.suffix in (".fd", ".img")], [])
        # The boot configuration's objects are compared too (the stand-in's list does not change here).
        self.assertTrue(all(e.get("bcd_objects") == 2 for e in snapshots if e.get("since") and "esp_files" in e))
        self.assertEqual(by["guest-3"]["since"], "native-2")
        self.assertEqual((by["native-2"]["pc_vars_changed"], by["native-2"]["guest_vars_changed"]), (["MTC"], []))
        self.assertEqual((by["guest-2"]["pc_vars_changed"], by["guest-2"]["guest_vars_changed"]), ([], ["BootNext", "MTC"]))
        self.assertEqual((by["guest-hv-full"]["guest_vars_changed"], by["guest-hv-full"]["session_vars_changed"]),
                         ([], ["BootNext", "MTC"]))         # a protected session writes only its own copy
        # Report 5.19, arm A, per guest start: the mirror, BootNext = Windows' entry (TUR's 00D0 is first in
        # BootOrder and excluded), the entry the firmware loaded, the store after against the mirror.
        sessions = {s["tag"]: s for s in results["sessions"]}
        for tag in [f"guest-{n}" for n in range(1, 6)] + ["state-fast-anyway", "state-locked-guest", "guest-hv-full"]:
            store = sessions[tag]["guest_store"]
            self.assertTrue(store["built_as"].startswith("mirror of the stand-in PC's store"), tag)
            self.assertEqual((store["boot_next"], store["windows_entry"]["number"], store["excluded"]),
                             ("0003", "0003", ["00D0"]), tag)
            self.assertEqual(sessions[tag]["firmware_loaded"]["number"], "0003", tag)
            after = store["after_session"]
            self.assertEqual((after["boot_next_gone"], after["added"], after["removed"], after["changed"]),
                             (True, ["MTC"], ["BootNext"], []), tag)
            self.assertEqual(len(store["mirror_sha256"]), 16)
        machines_seen = run.lines("machines")
        self.assertTrue(all(m["no_reboot"] for m in machines_seen if m["name"].startswith("guest-")))
        self.assertFalse(any(m["no_reboot"] for m in machines_seen if m["name"].startswith("pc-")))
        for tag, entry in (("native-0", "0003"), ("native-0b", "00D0"), ("native-0c", "00D0"), ("native-1", "00D0")):
            self.assertEqual(sessions[tag]["firmware_loaded"]["number"], entry, tag)
        native0c = results["scenarios"]["native0c"]
        self.assertTrue(native0c["result"].startswith("Windows started by itself with TUR's entry first, a second"))
        self.assertEqual((native0c["tur_entry_after"]["position"], native0c["pc_vars_changed_by_this_start"]),
                         (0, ["MTC"]))
        locked = states["locked_guest"]
        self.assertTrue(locked["locked"])
        self.assertTrue(locked["power_button_obeyed"])
        self.assertEqual(locked["discard"]["exit"], 0)
        self.assertTrue(all(e.get("esp_changed") == [] for e in snapshots[1:] if not e.get("guest_vars_only")))
        self.assertTrue(all(read["live"] == 0 for read in run.lines("esp_reads")))   # never with a machine running
        files = sorted((run.out / "boot-state").glob("*.json"))
        self.assertEqual(len(files), len(snapshots))
        self.assertTrue(all("bootmgfw.efi" in f.read_text() for f in files))
        for name in ("results.json", "results.md"):
            # The manifests (forward slashes, as the launcher lists files) are never in the results.
            self.assertNotIn("EFI/Microsoft/Boot/bootmgfw.efi", (run.out / name).read_text(), name)
        markdown = (run.out / "results.md").read_text()
        # Every table row has as many cells as its header (the start table gained and lost columns).
        for block in markdown.split("\n\n"):
            rows = [line for line in block.splitlines() if line.startswith("| ")]
            if len(rows) > 1:
                self.assertEqual({len(re.split(r"(?<!\\)\|", r)) for r in rows}, {len(re.split(r"(?<!\\)\|", rows[0]))},
                                 rows[0][:80])
        self.assertNotIn("Device-install events", markdown)
        self.assertIn("Boot00D0 1 of 4", markdown)
        self.assertIn("0003 Windows Boot Manager", markdown)
        for heading in ("## Phases (one workflow step each)", "## The host while the phases ran",
                        "## The guest's store, per guest start (report 5.19, arm A)",
                        "## Round trips (H1)", "## Boot state after each start", "## Windows' own boot records (H10)"):
            self.assertIn(heading, markdown)
        self.assertIn("0 sectors, 0 writes", markdown)

        # Windows' boot records: kept running where H10 compares them; the others say why they have none.
        records = {r["start"]: r for r in final["boot_records_by_start"]}
        for tag in ("native-0", "guest-2", "native-2", "native-5", "native-final"):     # guest-2, native-2: H10
            self.assertEqual(records[tag].get("boot_ms"), "50000", tag)
        self.assertTrue(records["native-1"]["none"].startswith("none: the start was ended"))
        self.assertTrue(records["state-fast-anyway"]["none"].startswith("a protected session"))
        self.assertNotIn("guest-hv-basic", records)          # it runs after final

        # The heartbeat: one check run, created once, then updated in place by every phase, with the trail.
        api = run.lines("api")
        self.assertEqual([r["method"] for r in api].count("POST"), 1)
        self.assertEqual(api[0]["method"], "POST")
        self.assertTrue(all(r["url"].endswith("/check-runs/4242") for r in api[1:]))
        self.assertGreaterEqual(len(api), 2 * len(names))
        self.assertEqual(api[0]["body"]["conclusion"], "neutral")
        last = api[-1]["body"]["output"]["summary"]
        self.assertIn(" trip-3: ", last)              # earlier phases' lines are still in the last summary
        self.assertIn(" controller: ", last)
        self.assertLessEqual(len(state["heartbeat_history"]), 40)
        monitor = (run.out / "host-monitor.jsonl").read_text().splitlines()
        self.assertEqual({json.loads(line)["phase"] for line in monitor}, set(names))
        self.assertTrue(any(json.loads(line).get("host") for line in monitor))       # the host, once per phase
        self.assertIn("## The host", markdown)
        self.assertEqual(list((run.out / "boot-state").glob("*-bootstat.json")), [])   # only in the separating run
        self.assert_no_secrets(run)
        # The cleanup touched only what is ours.
        calls = [" ".join(c) for c in run.lines("cleanup")]
        self.assertTrue(any("losetup -d /dev/loop3" in c for c in calls))
        self.assertFalse(any("loop0" in c for c in calls if "losetup -d" in c))
        self.assertFalse(any("ubuntu--vg-root" in c for c in calls))
        self.assertTrue(any("dmsetup remove --force tur-dualrun-0123456789ab" in c for c in calls))
        for forbidden in ("remove_all", "losetup -D", "pkill"):
            self.assertFalse(any(forbidden in c for c in calls + [" ".join(c) for c in run.lines("sh")]))
        self.assertEqual(run.outputs("install"), {"installed": "yes", "windows_ok": "yes", "harness_failed": "no"})

    def test_a_native_start_that_fails_stops_the_later_trips(self):
        import experiment
        run = self.make({"never_ready": ["pc-native-3"]})
        codes = {name: run.phase(name) for name in experiment.DEFAULT_PHASES}
        self.assertEqual(set(codes.values()), {0})
        results = run.results()
        trip = results["scenarios"]["trip-3"]
        self.assertTrue(trip["h1"]["kill_criterion_met"])
        self.assertFalse(trip["h1"]["native_reached_agent"])
        self.assertTrue(trip["stops_the_later_trips"].startswith("H1's kill criterion met in trip 3"))
        for name in ("trip-4", "trip-5", "states"):
            self.assertTrue(results["scenarios"][name]["not_run"].startswith("not started: H1's kill criterion met in trip 3"),
                            name)
        self.assertEqual(results["phases"]["final"]["status"], "ran")             # final still runs
        self.assertEqual(results["scenarios"]["final"]["start_to_agent_s"] is not None, True)
        self.assertTrue(run.state()["windows_ok"])                               # the guest of trip 3 did start
        self.assertNotIn("guest-guest-4", [m["name"] for m in run.lines("machines")])
        self.assertIn("KILL MET", (run.out / "results.md").read_text())

    def test_installation_that_restarts_is_asked_again(self):
        run = self.make({"restart_on_shutdown": ["pc-install"]})
        self.assertEqual(run.phase("install"), 0)
        install = run.results()["scenarios"]["install"]
        end = install["end"]
        self.assertIn("restarted_instead", end)
        self.assertEqual(end["restarted_instead"]["pending"]["servicing_reboot_pending"], True)
        self.assertIn("verdict", end["restart_record"])
        self.assertNotIn("forced_off", end)
        self.assertEqual(install["pending_before_shutdown"]["pending_file_renames"], 2)
        asked = [e["how"] for e in run.lines("ends") if e["machine"] == "pc-install"]
        self.assertEqual(asked, ["shutdown /s /t 0", "shutdown /s /t 0"])          # once more, not a power cut
        self.assertTrue((run.out / "facts" / "install-restarted-end-record.json").exists())

    def test_end_time_is_when_qemu_exited(self):
        run = self.make({"exit_before_answer": ["pc-native-0"]})
        for name in ("install", "native0"):
            self.assertEqual(run.phase(name), 0)
        native = {s["tag"]: s for s in run.results()["sessions"]}["native-0"]
        self.assertEqual(native["end_answer"], "QEMU exited before the agent answered")
        self.assertNotIn("end_error", native)
        self.assertLess(native["end_seconds"], 5)
        self.assertNotIn("forced_off", native)

    def test_power_button_not_obeyed_then_windows_is_asked(self):
        run = self.make({"power_button_ignored": ["guest-guest-2"]})
        for name in ("install", "native0", "trip-1", "trip-2"):
            self.assertEqual(run.phase(name), 0)
        guest = run.results()["scenarios"]["trip-2"]["guest"]
        self.assertIn("power_button_not_obeyed_after_s", guest)
        self.assertIsNone(guest["forced_off"])
        self.assertEqual([e["how"] for e in run.lines("ends") if e["machine"] == "guest-guest-2"],
                         ["power button", "shutdown /s /t 0"])

    def test_states_leaves_windows_shut_down(self):
        # No agent after the hibernation: the power button of the stand-in PC leaves Fast Startup behind,
        # so states starts Windows once more and shuts it down fully.
        run = self.make({"never_ready": ["pc-state-resume"]})
        for name in ("install", "native0", "states", "final"):
            self.assertEqual(run.phase(name), 0)
        states = run.results()["scenarios"]["states"]
        self.assertEqual(states["after_resume_and_full_shutdown"]["check"]["refusals"], ["TUR-DUALRUN-010"])
        self.assertIn("cleaning_start", states)
        self.assertTrue(states["ends_clean"])
        self.assertEqual(states["after_cleaning_start"]["check"]["refusals"], [])
        self.assertNotIn("left_not_shut_down", run.state())

    def test_installation_that_does_not_finish(self):
        run = self.make({"never_ready": ["pc-install"]})
        self.assertEqual(run.phase("install"), 0)                 # a finding, not a harness failure
        self.assertEqual(run.outputs("install")["installed"], "no")
        self.assertEqual(run.phase("native0"), 0)
        results = run.results()
        self.assertEqual(results["scenarios"]["install"]["stopped_by"], "QEMU exited")
        self.assertEqual(results["phases"]["install"]["status"],
                         "not finished: Windows was not installed; stopped by QEMU exited")
        self.assertEqual(results["scenarios"]["native0"],
                         {"not_run": "the installation did not finish (or did not run in this job)"})
        self.assertEqual(results["phases"]["native0"]["status"], "not run")
        self.assertFalse(run.state()["installed"])
        self.assertIn("password", run.state())        # kept before Setup started

    def test_windows_that_no_longer_starts(self):
        run = self.make({"never_ready": ["pc-native-0"]})
        for name in ("install", "native0", "trip-1", "final"):
            self.assertEqual(run.phase(name), 0)
        results = run.results()
        self.assertFalse(run.state()["windows_ok"])
        self.assertEqual(results["scenarios"]["trip-1"], {"not_run": "Windows no longer starts; see the earlier phases"})
        self.assertEqual(results["phases"]["final"]["status"], "ran")          # final runs anyway
        # No baseline was taken (native0 never reached the agent): no comparison is claimed.
        self.assertNotIn("boot_drivers_same_as_before_any_guest_session", results["scenarios"]["final"])
        self.assertEqual(results["phases"]["native0"]["windows_ok_after"], False)

    def test_harness_error_and_refused_set(self):
        run = self.make({"crash_on_start": ["guest-guest-1"], "refuse_start": ["guest-guest-hv-full"]})
        codes = {name: run.phase(name) for name in ("install", "native0", "trip-1", "trip-2",
                                                    "guest-hv-basic", "guest-hv-full", "controller")}
        self.assertEqual(codes["trip-1"], 1)                       # a harness error fails its step...
        self.assertEqual(run.outputs("trip-1")["harness_failed"], "yes")
        self.assertEqual(codes["trip-2"], 0)                       # ...and the next phase still runs
        results = run.results()
        self.assertEqual(results["phases"]["trip-1"]["status"], "harness error")
        self.assertIn("ZeroDivisionError", results["scenarios"]["trip-1"]["harness_error"])
        self.assertEqual(results["phases"]["trip-2"]["status"], "ran")
        full = results["scenarios"]["guest-hv-full"]
        self.assertIn("QEMU did not start", full["start_error"])   # no fallback to another set
        self.assertEqual(codes["guest-hv-full"], 0)
        self.assertEqual(run.state()["hyperv_works"], {"basic": True, "full": False})
        self.assertEqual(results["scenarios"]["controller"]["hyperv_chosen"], "basic")

    def test_boot_state_changes_are_attributed_to_one_start(self):
        run = self.make({"esp_change_after": "pc-native-2", "driver_added": True})
        for name in ("install", "native0", "trip-1", "trip-2", "trip-3", "final"):
            self.assertEqual(run.phase(name), 0)
        results = run.results()
        changed = {e["after"]: e.get("esp_changed") for e in results["boot_state"] if not e.get("guest_vars_only")}
        self.assertEqual(changed, {"installation": None, "native-0": [], "guest-1": [], "native-1": [], "guest-2": [],
                                   "native-2": ["EFI/Microsoft/Boot/BCD"], "guest-3": [], "native-3": [],
                                   "native-final": []})
        final = results["scenarios"]["final"]
        self.assertEqual(final["boot_partition_files"]["changed"], ["EFI/Microsoft/Boot/BCD"])
        self.assertEqual(final["boot_drivers_added"], ["viostor"])
        self.assertFalse(final["boot_drivers_same_as_before_any_guest_session"])
        session = {s["tag"]: s for s in results["sessions"]}["native-2"]
        self.assertEqual(session["boot_state_after"]["esp_changed"], ["EFI/Microsoft/Boot/BCD"])
        self.assertIn("changed: BCD", (run.out / "results.md").read_text())

    def test_dropped_writes_are_kept(self):
        dropped = {"counted_by": "dm-stats", "writes": 4, "sectors": 32, "errors": [],
                   "areas": [{"partition": 6, "start_sector": 100, "area_sectors": 8, "sectors_written": 32, "writes": 4}]}
        run = self.make({"dropped": dropped})
        for name in ("install", "native0", "trip-1"):
            self.assertEqual(run.phase(name), 0)
        guest = {s["tag"]: s for s in run.results()["sessions"]}["guest-1"]
        self.assertEqual(guest["detach"]["dropped_writes"], dropped)
        self.assertEqual(run.results()["scenarios"]["trip-1"]["guest"]["detach"]["dropped_writes"]["sectors"], 32)
        self.assertIn("32 sectors, 4 writes", (run.out / "results.md").read_text())

    def test_refused_direct_start_goes_through_a_committed_layer(self):
        run = self.make({"refuse_direct": True})
        for name in ("install", "native0", "trip-1"):
            self.assertEqual(run.phase(name), 0)
        trip = run.results()["scenarios"]["trip-1"]
        self.assertTrue(trip["via_layer"])
        self.assertEqual(trip["direct_start_refused"]["refusals"], ["TUR-DUALRUN-011"])
        self.assertEqual(trip["committed_layer"]["committed"], True)
        self.assertTrue(any(c[0] == "commit" for c in run.lines("tool")))

    def test_heartbeat_trail_is_carried_and_redacted(self):
        run = self.make()
        self.assertEqual(run.phase("install"), 0)
        state = run.state()
        password = state["password"]
        # A line that somehow holds the password must not leave the runner when it is carried on.
        state["heartbeat_history"] = state["heartbeat_history"] + [f"planted line with {password} and {TOKEN}"]
        path = run.work / "vm" / "state.json"
        path.write_text(json.dumps(state))
        self.assertEqual(run.phase("native0"), 0)
        api = run.lines("api")
        summary = api[-1]["body"]["output"]["summary"]
        self.assertIn(" install: ", summary)
        self.assertIn("planted line with *** and ***", summary)
        self.assert_no_secrets(run)

    def test_budget_is_kept_across_invocations(self):
        run = self.make(budget=31)
        self.assertEqual(run.phase("install"), 0)
        deadline = run.state()["budget_deadline"]
        run.case["budget"] = 300                     # a later invocation asking for more does not get it
        run.write_case()
        self.assertEqual(run.phase("native0"), 0)
        self.assertEqual(run.state()["budget_deadline"], deadline)
        # Time passes: 20 minutes of budget left. states (30) would eat final's 10: not started; final runs.
        state = run.state()
        state["budget_deadline"] = time.time() + 20 * 60
        (run.work / "vm" / "state.json").write_text(json.dumps(state))
        for name in ("states", "final"):
            self.assertEqual(run.phase(name), 0)
        results = run.results()
        self.assertEqual(results["phases"]["native0"]["status"], "ran")
        self.assertTrue(results["scenarios"]["states"]["not_run"].startswith("time budget:"))
        self.assertIn("10 kept for final", results["scenarios"]["states"]["not_run"])
        self.assertEqual(results["phases"]["final"]["status"], "ran")
        self.assertLessEqual(results["phases"]["native0"]["budget_minutes_left"], 31)

    def test_job_limit_cuts_the_budget(self):
        # The job started an hour ago with a 100-minute limit: 25 minutes are kept for cleanup and
        # upload, so 15 are left, fewer than the installation needs.
        run = self.make(budget=300, job_started=time.time() - 3600, job_minutes=100)
        self.assertEqual(run.phase("install"), 0)
        self.assertTrue(run.results()["scenarios"]["install"]["not_run"].startswith("time budget:"))
        self.assertAlmostEqual(run.state()["budget_deadline"], time.time() + 15 * 60, delta=60)

    def test_a_leftover_qemu_is_removed_and_recorded(self):
        run = self.make()
        self.assertEqual(run.phase("install"), 0)
        # A step stopped by its limit left its QEMU (own session) and its PID file behind.
        pid = 3999998
        (run.tmp / "proc" / str(pid)).mkdir()
        (run.tmp / "proc" / str(pid) / "cmdline").write_bytes(
            b"\0".join([b"qemu-system-x86_64", b"-qmp", f"unix:{run.work}/vm/run/native-0/qmp.sock".encode()]))
        (run.work / "vm" / "run" / "native-0").mkdir(parents=True, exist_ok=True)
        (run.work / "vm" / "run" / "native-0" / "qemu.pid").write_text(f"{pid}\n")
        self.assertEqual(run.phase("native0"), 0)
        left = run.results()["phases"]["native0"]["left_by_an_earlier_step"]
        self.assertEqual([(p["pid"], p["what"], p["found_by"]) for p in left["processes"]], [(pid, "qemu", "pid file")])
        self.assertEqual(run.lines("killed"), [pid])

    # -- phase native0b: TUR's firmware entry and its safety net --------------------------------

    def test_windows_puts_its_entry_ahead_of_turs(self):
        # The stand-in Windows of native-1 does what native-2 of run 48619184277 did: a further "Windows Boot
        # Manager", first. Every snapshot after says where TUR's entry stands.
        run = self.make({"windows_entry_first": ["pc-native-1"]})
        for name in ("install", "native0", "native0b", "trip-1", "trip-2"):
            self.assertEqual(run.phase(name), 0)
        by = {e["after"]: e for e in run.results()["boot_state"]}
        self.assertEqual(by["native-0b"]["tur_entry"]["position"], 0)
        self.assertEqual(by["guest-1"]["tur_entry"]["position"], 0)
        moved = by["native-1"]["tur_entry"]
        self.assertEqual((moved["exists"], moved["same_value"], moved["position"], moved["of"]), (True, True, 1, 5))
        self.assertEqual(moved["first"], "00D1 Windows Boot Manager")
        self.assertEqual(by["native-1"]["pc_vars_boot_after"]["boot_order"][:2], ["00D1", "00D0"])
        self.assertEqual(by["native-2"]["tur_entry"]["position"], 1)
        self.assertIn("Boot00D0 2 of 5; first: 00D1 Windows Boot Manager", (run.out / "results.md").read_text())

    def test_native0b_that_fails_puts_the_store_back(self):
        run = self.make({"never_ready": ["pc-native-0b"]})
        for name in ("install", "native0", "native0b", "trip-1"):
            self.assertEqual(run.phase(name), 0)
        results, state = run.results(), run.state()
        native0b = results["scenarios"]["native0b"]
        self.assertTrue(native0b["write"]["written"])
        self.assertEqual(native0b["restore"]["why"], "native-0b did not reach the agent")
        self.assertTrue(native0b["restore"]["restored"])
        self.assertTrue(native0b["result"].endswith("the trips run without the entry"))
        self.assertIsNotNone(native0b["verify_start"]["start_to_agent_s"])
        self.assertEqual(state["tur_entry"]["stage"], "restored")
        self.assertTrue(state["windows_ok"])
        self.assertIsNotNone(native0b["no_agent"])
        from dualrunlib import ovmfvars
        current = ovmfvars.current((run.work / "vm" / "vars-pc.fd").read_bytes())
        self.assertNotIn("Boot00D0", current)
        self.assertEqual(current["BootOrder"], bytes([3, 0, 2, 0, 0, 0]))
        self.assertEqual(results["phases"]["trip-1"]["status"], "ran")
        by = {e["after"]: e for e in results["boot_state"]}
        self.assertEqual(by["native-1"]["tur_entry"]["note"], "the harness removed it")
        tags = [s["tag"] for s in results["sessions"]]
        self.assertEqual(tags[:5], ["install", "native-0", "native-0b", "native-0b-restored", "guest-1"])

    def test_native0b_and_its_verification_both_fail(self):
        run = self.make({"never_ready": ["pc-native-0b", "pc-native-0b-restored"]})
        for name in ("install", "native0", "native0b", "trip-1", "states", "final"):
            self.assertEqual(run.phase(name), 0)
        results = run.results()
        self.assertFalse(run.state()["windows_ok"])
        self.assertIn("Windows does not start by itself", results["scenarios"]["native0b"]["result"])
        for name in ("trip-1", "states"):
            self.assertEqual(results["scenarios"][name], {"not_run": "Windows no longer starts; see the earlier phases"})
        self.assertEqual(results["phases"]["final"]["status"], "ran")

    def test_native0b_entry_that_cannot_be_written(self):
        # The stand-in PC's store is full after native-0: the writer refuses, nothing is started, the store is as
        # before, and the trips run without the entry.
        run = self.make({"fill_store": ["pc-native-0"]})
        for name in ("install", "native0", "native0b"):
            self.assertEqual(run.phase(name), 0)
        self.assertEqual((run.work / "vm" / "vars-pc.fd").read_bytes(),
                         pathlib.Path(run.state()["tur_entry"]["backup"]).read_bytes())
        self.assertEqual(run.phase("trip-1"), 0)
        results = run.results()
        native0b = results["scenarios"]["native0b"]
        self.assertFalse(native0b["write"]["written"])
        self.assertIn("full", native0b["write"]["error"])
        self.assertNotIn("pc-native-0b", [m["name"] for m in run.lines("machines")])
        self.assertEqual(run.state()["tur_entry"]["stage"], "not written")
        self.assertTrue(results["phases"]["native0b"]["status"].startswith("not run: not written ("))
        self.assertEqual(results["phases"]["trip-1"]["status"], "ran")

    def test_native0b_stopped_from_outside_is_put_back_by_the_next_phase(self):
        run = self.make({"die_on_start": ["pc-native-0b"]})
        for name in ("install", "native0"):
            self.assertEqual(run.phase(name), 0)
        self.assertEqual(run.phase("native0b"), 1)                 # the process is gone, no cleanup ran
        self.assertEqual(run.state()["tur_entry"]["stage"], "starting")
        self.assertEqual(run.phase("trip-1"), 0)
        results = run.results()
        restored = results["phases"]["trip-1"]["tur_entry_restored"]
        self.assertTrue(restored["restored"])
        self.assertIn("phase native0b did not finish (stage starting)", restored["why"])
        self.assertEqual(results["scenarios"]["native0b"]["restored_by_a_later_phase"], restored)
        from dualrunlib import ovmfvars
        self.assertNotIn("Boot00D0", ovmfvars.current((run.work / "vm" / "vars-pc.fd").read_bytes()))

    # -- ends: every answer kept; the power button before the power cut ---------------------

    def test_shutdown_without_effect_then_the_power_button(self):
        # As state-resume of run 48619184277: `shutdown` answers, Windows stays up. Now: the probe sees no sign,
        # Windows' own record is read, the power button follows, and Windows obeys it.
        run = self.make({"shutdown_ignored": ["pc-native-0"]})
        for name in ("install", "native0"):
            self.assertEqual(run.phase(name), 0)
        native = {s["tag"]: s for s in run.results()["sessions"]}["native-0"]
        self.assertEqual([r["how"] for r in native["end_requests"]], ["shutdown", "powerdown"])
        self.assertEqual(native["end_requests"][0]["exit"], 0)
        self.assertEqual(native["end_requests"][1]["step"], "the power button after the request")
        probe = native["end_probe"]
        self.assertEqual((probe["agent_answers"], probe["screen_says_going_down"], probe["going_down"]),
                         (True, False, False))
        self.assertIn("events", probe["windows_recorded_since_request"])
        self.assertTrue(native["power_button_after_request"]["obeyed"])
        self.assertNotIn("forced_off", native)
        self.assertEqual(run.state()["last_end"]["forced_off"], False)

    def test_a_sign_of_going_down_is_given_its_time_first(self):
        # The screen says Windows is going down: the wait goes on to the request's own limit (here 1.5 s for
        # 420 s), and only then the power button.
        run = self.make({"shutdown_ignored": ["pc-native-0"], "screen_text": {"pc-native-0": "Shutting down"},
                         "end_timeout": 1.5})
        for name in ("install", "native0"):
            self.assertEqual(run.phase(name), 0)
        native = {s["tag"]: s for s in run.results()["sessions"]}["native-0"]
        self.assertEqual((native["end_probe"]["screen_says_going_down"], native["end_probe"]["going_down"]), (True, True))
        self.assertTrue(native["end_probe"]["agent_answers"])        # the stand-in's agent still answers
        self.assertGreaterEqual(native["power_button_after_request"]["pressed_after_s"], 1.4)
        self.assertTrue(native["power_button_after_request"]["obeyed"])

    def test_power_cut_is_last_and_final_says_it_follows_one(self):
        run = self.make({"shutdown_ignored": ["pc-native-0"], "power_button_ignored": ["pc-native-0"]})
        for name in ("install", "native0", "final"):
            self.assertEqual(run.phase(name), 0)
        results = run.results()
        native = {s["tag"]: s for s in results["sessions"]}["native-0"]
        self.assertEqual([r["how"] for r in native["end_requests"]], ["shutdown", "powerdown", "power cut"])
        self.assertFalse(native["power_button_after_request"]["obeyed"])
        self.assertIn("forced_off", native)
        self.assertTrue(any(s["tag"] == "did-not-stop" for s in run.lines("screens")))
        final = results["scenarios"]["final"]
        self.assertTrue(final["follows_a_power_cut"])
        self.assertEqual(final["follows"]["start"], "native-0")

    def test_states_forced_off_runs_the_cleaning_start(self):
        run = self.make({"shutdown_ignored": ["pc-state-resume"], "power_button_ignored": ["pc-state-resume"]})
        for name in ("install", "native0", "states", "final"):
            self.assertEqual(run.phase(name), 0)
        results = run.results()
        states = results["scenarios"]["states"]
        # Windows did not shut down by itself (and the stand-in's disk still holds its hibernation, so the
        # check-list refuses too): not clean, so the cleaning start runs, recorded as such.
        self.assertEqual((states["windows_shut_down_itself"], states["checklist_accepts_at_end"]), (False, False))
        self.assertEqual(states["forced_off"], ["state-resume"])
        self.assertEqual(states["ends"][-1]["start"], "state-resume")
        self.assertTrue(states["ends"][-1]["forced_off"])
        self.assertTrue(states["ends"][-1]["no_sign_of_going_down"])
        self.assertIn("forced off: state-resume", states["cleaning_start"]["why"])
        self.assertEqual(states["after_cleaning"], {"windows_shut_down_itself": True, "checklist_accepts_at_end": True})
        self.assertTrue(states["ends_clean"])
        clean = {s["tag"]: s for s in results["sessions"]}["state-clean"]
        self.assertTrue(clean["purpose"].startswith("cleaning start before final"))
        final = results["scenarios"]["final"]
        self.assertEqual(final["follows"]["start"], "state-clean")
        self.assertFalse(final["follows_a_power_cut"])

    # -- early screens, devices, the boot configuration --------------------------------------

    def test_a_repair_screen_in_the_first_seconds_meets_the_kill(self):
        run = self.make({"screen_text": {"pc-native-1": "Preparing Automatic Repair",
                                         "guest-guest-1": "Scanning and repairing drive (C:): 12% complete"}})
        for name in ("install", "native0", "native0b", "trip-1"):
            self.assertEqual(run.phase(name), 0)
        trip = run.results()["scenarios"]["trip-1"]
        self.assertEqual(trip["h1"]["repair_or_recovery_screens_seen"], ["disk-repair", "recovery"])
        self.assertTrue(trip["h1"]["kill_criterion_met"])
        self.assertEqual(trip["native"]["early_screens"]["repair_screens"][0]["name"], "recovery")
        self.assertEqual(trip["guest"]["repair_screens_seen"], ["disk-repair"])
        lines = (run.out / "sessions" / "native-1" / "early-screens.jsonl").read_text().splitlines()
        self.assertEqual(json.loads(lines[0])["repair"], "recovery")
        self.assertEqual(list(run.out.rglob("*.png")), [])             # no picture kept by the early samples
        # A disk repair alone is recorded, not a kill.
        run2 = self.make({"screen_text": {"guest-guest-1": "Scanning and repairing drive (C:)"}})
        for name in ("install", "native0", "trip-1"):
            self.assertEqual(run2.phase(name), 0)
        self.assertFalse(run2.results()["scenarios"]["trip-1"]["h1"]["kill_criterion_met"])

    def test_devices_and_boot_configuration_compared_start_by_start(self):
        added = "VMBUS\\{F8615163-DF3E-46C5-913F-F2D2F965ED0E}\\1"
        run = self.make({"device_added": {"guest-guest-1": added}, "bcd_object_after": "guest-guest-1",
                         "late_device": "ACPI\\LATE0001\\0"})
        for name in ("install", "native0", "trip-1"):
            self.assertEqual(run.phase(name), 0)
        results = run.results()
        sessions = {s["tag"]: s for s in results["sessions"]}
        guest = sessions["guest-1"]["facts"]["devices_changes"]
        self.assertEqual(guest["known_since"], "native-0")
        self.assertEqual(guest["known_added"], [f"{added} (System: new)"])
        self.assertEqual(guest["known_gone"], [])
        self.assertNotIn("present_since", guest)               # the first guest start: no guest before it
        native = sessions["native-1"]["facts"]["devices_changes"]
        self.assertEqual((native["known_added"], native["present_since"]), ([], "native-0"))
        self.assertIn("ACPI\\LATE0001\\0 (System: late)", sessions["native-0"]["facts_late"]["devices_changes"]["present_added"])
        self.assertIn("+1 / -0", (run.out / "results.md").read_text())
        by = {e["after"]: e for e in results["boot_state"]}
        self.assertEqual(by["guest-1"]["bcd_added"], ["{11111111-0000-0000-0000-000000000001} 101fffff Windows Boot Manager"])
        self.assertEqual(by["guest-1"]["bcd_firmware_display_order_after"][0], "{11111111-0000-0000-0000-000000000001}")
        self.assertNotIn("bcd_added", by["native-1"])

    # -- report 5.19, arm A: shutdown on a locked Windows, restarts inside the guest, the mirror's fallback -----

    def test_locked_shutdown_is_asked_again_with_force(self):
        # As state-resume of run 48649937193: `shutdown /s /t 0` answers 1271. That answer is kept, the request is
        # sent again with /f, Windows goes down: no power button, no power cut, no cleaning start.
        run = self.make({"shutdown_locked": ["pc-state-resume", "guest-guest-1"]})
        for name in ("install", "native0", "trip-1", "states", "final"):
            self.assertEqual(run.phase(name), 0)
        results = run.results()
        sessions = {s["tag"]: s for s in results["sessions"]}
        for tag in ("state-resume", "guest-1"):
            s = sessions[tag]
            self.assertEqual([(r["how"], r.get("exit"), r.get("command")) for r in s["end_requests"]],
                             [("shutdown", 1271, None), ("shutdown", 0, "shutdown /s /f /t 0")], tag)
            locked = s["locked_at_end"]
            self.assertEqual(locked["first_answer"]["exit"], 1271)
            self.assertIn("locked", locked["first_answer"]["printed"])
            self.assertEqual((locked["asked_again_with"], locked["forced_answer"]["exit"]), ("shutdown /s /f /t 0", 0))
            self.assertIsInstance(locked["seconds_from_forced_request_to_exit"], float)
            self.assertFalse(locked["ended_by_power_cut"])
            self.assertNotIn("forced_sent_epoch", locked)
            self.assertNotIn("forced_off", s)
        self.assertEqual([e["how"] for e in run.lines("ends") if e["machine"] == "pc-state-resume"],
                         ["shutdown /s /t 0", "shutdown /s /f /t 0"])
        states = results["scenarios"]["states"]
        self.assertTrue(states["ends_clean"])
        self.assertNotIn("cleaning_start", states)
        self.assertEqual(states["shutdown_after_resume"]["locked_at_end"]["first_answer"]["exit"], 1271)
        self.assertIn("shutdown /f at", (run.out / "results.md").read_text())

    def test_guest_restart_is_started_again(self):
        # Under -no-reboot a restart inside the guest ends QEMU (SHUTDOWN reason guest-reset): recorded, the store
        # rebuilt with BootNext, the guest started again; once before the agent, once instead of shutting down.
        run = self.make({"restart_in_guest": {"guest-guest-1": 1}, "restart_on_end": ["guest-guest-1"]})
        for name in ("install", "native0", "native0b", "trip-1"):
            self.assertEqual(run.phase(name), 0)
        results = run.results()
        self.assertEqual(results["phases"]["trip-1"]["status"], "ran")
        guest = {s["tag"]: s for s in results["sessions"]}["guest-1"]
        restarts = guest["guest_restarted_itself"]
        self.assertEqual([r["when"] for r in restarts],
                         ["before the agent's hello", "when asked to end (shutdown): it restarted instead"])
        self.assertTrue(all(r["qemu_exit_reason"] == "guest-reset" for r in restarts))
        self.assertEqual([r["agent_had_answered"] for r in restarts], [False, True])
        # ONE store for the session (report 5.20): built once; at each restart BootNext was gone (the firmware had
        # spent it) and was set again; the store against the first start's mirror is kept per restart.
        for r in restarts:
            self.assertEqual(r["boot_next_before_rearm"], "gone")
            self.assertTrue(r["rearmed"].startswith("BootNext set again to 0003 (the same rule"))
            self.assertTrue(r["store_against_mirror"]["boot_next_gone"])
            self.assertEqual(r["qemu_exit_event"], {"guest": True, "reason": "guest-reset"})
        self.assertIn("not_read", restarts[0]["firmware_loaded"])     # ended before the first sample: not a guess
        self.assertEqual(restarts[1]["firmware_loaded"]["number"], "0003")
        self.assertEqual(guest["guest_store"]["boot_next"], "0003")
        self.assertTrue(guest["guest_store"]["after_session"]["boot_next_gone"])
        self.assertIn("verdict", guest["restart_record"])           # Windows' own record of why, read afterwards
        self.assertEqual(len([m for m in run.lines("machines") if m["name"] == "guest-guest-1"]), 3)
        mirrors = [c for c in run.lines("tool") if c[0] == "vars" and "--mirror-from" in c]
        self.assertEqual(len(mirrors), 1)                              # built once, before the first start
        # The store of each start again is the store the start before left, byte for byte, except BootNext.
        from dualrunlib import ovmfvars
        for n in (1, 2):
            left = (run.tmp / f"store-guest-guest-1-{n - 1}-end.fd").read_bytes()
            given = (run.tmp / f"store-guest-guest-1-{n}-start.fd").read_bytes()
            found = ovmfvars.diff(left, given)
            self.assertEqual((found["added"], found["removed"], found["changed"]), (["BootNext"], [], []), n)
            written = next(v for v in ovmfvars.variables(given) if v["valid"] and v["name"] == "BootNext")
            self.assertEqual(len(left), len(given))
            self.assertTrue(all(written["offset"] <= i < written["next"] for i in range(len(left))
                                if left[i] != given[i]), n)
            self.assertEqual(ovmfvars.current(given)["MTC"], ovmfvars.current(left)["MTC"])   # the firmware's own stay
        self.assertTrue(results["scenarios"]["trip-1"]["h1"]["guest_reached_agent"])
        self.assertTrue(guest["detach"]["exit"] == 0)                  # detached once, after the last start
        self.assertEqual(len([s for s in results["sessions"] if s["tag"] == "guest-1"]), 1)
        self.assertIn("guest restarted itself x2", (run.out / "results.md").read_text())

    def test_guest_reset_before_boot_next_was_spent(self):
        # The firmware resets the guest before it reaches BootNext: the store is given again exactly as it was,
        # BootNext neither written twice nor changed.
        run = self.make({"restart_in_guest": {"guest-guest-1": 1}, "reset_before_boot_next": ["guest-guest-1"]})
        for name in ("install", "native0", "native0b", "trip-1"):
            self.assertEqual(run.phase(name), 0)
        guest = {s["tag"]: s for s in run.results()["sessions"]}["guest-1"]
        restart = guest["guest_restarted_itself"][0]
        self.assertEqual(restart["boot_next_before_rearm"], "0003")
        self.assertTrue(restart["rearmed"].startswith("no: BootNext was still there"))
        self.assertEqual(restart["store_against_mirror"]["added"] + restart["store_against_mirror"]["changed"], [])
        self.assertEqual((run.tmp / "store-guest-guest-1-0-start.fd").read_bytes(),
                         (run.tmp / "store-guest-guest-1-1-start.fd").read_bytes())
        self.assertTrue(guest["guest_store"]["after_session"]["boot_next_gone"])

    def test_guest_that_keeps_restarting_fails_the_phase(self):
        run = self.make({"restart_in_guest": {"guest-guest-1": 9}})
        for name in ("install", "native0"):
            self.assertEqual(run.phase(name), 0)
        self.assertEqual(run.phase("trip-1"), 1)                     # the step fails, with the evidence...
        self.assertEqual(run.phase("trip-2"), 0)                     # ...and the next phase still runs
        results = run.results()
        self.assertTrue(results["phases"]["trip-1"]["status"].startswith("failed: guest-1: the guest restarted itself 3"))
        trip = results["scenarios"]["trip-1"]
        self.assertEqual(len(trip["guest"]["guest_restarted_itself"]), 3)
        self.assertIn("not started again", trip["guest"]["guest_restart_limit"])
        self.assertFalse(trip["h1"]["guest_reached_agent"])
        self.assertTrue(trip["h1"]["native_reached_agent"])          # Windows by itself still started
        self.assertEqual(len([m for m in run.lines("machines") if m["name"] == "guest-guest-1"]), 3)
        self.assertEqual(run.outputs("trip-1")["harness_failed"], "yes")

    def test_mirror_that_cannot_be_built_is_recorded_as_not_arm_a(self):
        run = self.make({"mirror_fails": True})
        for name in ("install", "native0", "trip-1"):
            self.assertEqual(run.phase(name), 0)
        store = {s["tag"]: s for s in run.results()["sessions"]}["guest-1"]["guest_store"]
        self.assertIn("NOT arm A", store["built_as"])
        self.assertIn("no Windows entry", store["mirror_error"])
        self.assertEqual(store["fallback_entry"]["entry"], "00D0")

    def test_native0c_without_turs_entry_is_not_started(self):
        run = self.make({"fill_store": ["pc-native-0"]})
        for name in ("install", "native0", "native0b", "native0c"):
            self.assertEqual(run.phase(name), 0)
        native0c = run.results()["scenarios"]["native0c"]
        self.assertTrue(native0c["result"].startswith("not started: TUR's entry is not in place"))
        self.assertTrue(run.results()["phases"]["native0c"]["status"].startswith("refused: not started: TUR's entry"))
        self.assertNotIn("pc-native-0c", [m["name"] for m in run.lines("machines")])

    def test_native0c_that_fails_puts_the_store_back(self):
        run = self.make({"never_ready": ["pc-native-0c"]})
        for name in ("install", "native0", "native0b", "native0c", "trip-1"):
            self.assertEqual(run.phase(name), 0)
        results, state = run.results(), run.state()
        native0c = results["scenarios"]["native0c"]
        self.assertEqual(native0c["restore"]["why"], "native-0c did not reach the agent")
        self.assertTrue(native0c["restore"]["restored"])
        self.assertTrue(native0c["result"].endswith("the trips run without the entry"))
        self.assertEqual(state["tur_entry"]["stage"], "restored")
        from dualrunlib import ovmfvars
        self.assertNotIn("Boot00D0", ovmfvars.current((run.work / "vm" / "vars-pc.fd").read_bytes()))
        tags = [s["tag"] for s in results["sessions"]]
        self.assertEqual(tags[:6], ["install", "native-0", "native-0b", "native-0c", "native-0c-restored", "guest-1"])

    def test_native0c_stopped_from_outside_keeps_the_entry(self):
        run = self.make({"die_on_start": ["pc-native-0c"]})
        for name in ("install", "native0", "native0b"):
            self.assertEqual(run.phase(name), 0)
        self.assertEqual(run.phase("native0c"), 1)
        self.assertEqual(run.phase("trip-1"), 0)
        results = run.results()
        self.assertNotIn("tur_entry_restored", results["phases"]["trip-1"])
        from dualrunlib import ovmfvars
        self.assertIn("Boot00D0", ovmfvars.current((run.work / "vm" / "vars-pc.fd").read_bytes()))

    # -- the separating run (report 5.22, 5.23) ----------------------------------------------------

    def test_separating_run(self):
        import experiment
        run = self.make()
        self.assertEqual(experiment.SEPARATING_PHASES,
                         ["install", "native0", "native0b", "states-a", "swap", "states-b", "locked-guest", "final"])
        codes = {name: run.phase(name) for name in experiment.SEPARATING_PHASES}
        self.assertEqual(set(codes.values()), {0}, run.stdout[-3000:])
        results, state = run.results(), run.state()
        self.assertEqual(list(results["phases"]), experiment.SEPARATING_PHASES)
        self.assertEqual({p["status"] for p in results["phases"].values()}, {"ran"})
        sessions = {s["tag"]: s for s in results["sessions"]}
        a, b = results["scenarios"]["states-a"], results["scenarios"]["states-b"]
        # The same scenario twice, its starts named per pass; TUR's entry first in a, Windows' in b.
        for name, record, first in (("a", a, "00D0"), ("b", b, "0003")):
            self.assertEqual(record["entry_first_in_the_pcs_boot_order"], first, name)
            self.assertEqual(record["waits_given_up_after_s"], {"end_request": 180, "resume": 180})
            self.assertTrue(record["fast_startup_refused"] and record["hibernation_refused"] and record["ends_clean"])
            for tag in ("state-prepare", "state-fast", "state-after-fast", "state-resume"):
                self.assertEqual(sessions[f"{tag}-{name}"]["firmware_loaded"]["number"], first, (tag, name))
            self.assertEqual(sessions[f"state-fast-anyway-{name}"]["firmware_loaded"]["number"], "0003")
            self.assertNotIn("locked_guest", record)                       # its own phase here
        swap = results["scenarios"]["swap"]
        self.assertTrue(swap["write"]["written"], swap)
        self.assertEqual((swap["write"]["boot_order_before"], swap["write"]["boot_order_after"]),
                         (["00D0", "0003", "0002", "0000"], ["0003", "00D0", "0002", "0000"]))
        self.assertEqual(sessions["native-swap"]["firmware_loaded"]["number"], "0003")
        self.assertEqual(state["swap"]["stage"], "done")
        by = {e["after"]: e for e in results["boot_state"]}
        self.assertEqual(by["swap-written"]["pc_vars_changed"], ["BootOrder"])
        self.assertEqual({k: by["native-swap"]["tur_entry"][k] for k in ("exists", "same_value", "position")},
                         {"exists": True, "same_value": True, "position": 1})
        self.assertEqual(results["scenarios"]["locked-guest"]["locked_guest"]["power_button_obeyed"], True)
        # Report 5.22's instruments: BOOTSTAT.DAT per snapshot of the instrumented phases (TUR's JSON, never the
        # file), every variable's name, screens while the resume is waited for; the host.
        kept = sorted((run.out / "boot-state").glob("*-bootstat.json"))
        self.assertTrue(any("state-resume-a" in p.name for p in kept) and any("native-swap" in p.name for p in kept))
        self.assertFalse(any("native-0" in p.name for p in kept))         # not in the phases before
        first = json.loads(kept[0].read_text())
        self.assertEqual((first["bytes"], first["nonzero_runs"][0]["offset"]), (65536, 0))
        self.assertTrue(any(json.loads(p.read_text())["changed_since_previous_snapshot"] for p in kept[1:]))
        self.assertIn(f"BootOrder-{experiment.ovmfvars.GLOBAL}", by["native-swap"]["pc_vars_names"])
        guard = subprocess.run([sys.executable, "-B", str(CI / "artifact-guard.py"), str(run.out)],
                               capture_output=True, text=True)
        self.assertEqual(json.loads((run.out / "artifact-guard.json").read_text())["removed"], [], guard.stdout)
        markdown = (run.out / "results.md").read_text()
        self.assertIn("## `states`, per pass", markdown)
        self.assertIn("| states-a | 00D0 |", markdown)
        self.assertIn("| states-b | 0003 |", markdown)
        self.assertNotIn("guest-guest-1", [m["name"] for m in run.lines("machines")])     # no trips

    def test_hangs_are_given_up_and_a_key_press_is_tried(self):
        # As run 48674813843 on the AMD host: the Fast Startup shutdown does not finish; the resume stays silent.
        run = self.make({"shutdown_ignored": ["pc-state-fast-a"], "power_button_ignored": ["pc-state-fast-a"],
                         "stalled": ["pc-state-resume-a"], "separating_wait": 0.5,
                         "shutdown_locked": ["pc-state-resume-a"]})
        for name in ("install", "native0", "native0b", "states-a"):
            self.assertEqual(run.phase(name), 0)
        sessions = {s["tag"]: s for s in run.results()["sessions"]}
        fast = sessions["state-fast-a"]
        self.assertTrue(fast["forced_off"])
        self.assertEqual(fast["stall_pokes"][0]["why"], "hybrid not done")
        resume = sessions["state-resume-a"]
        self.assertIsNone(resume["start_to_agent_s"])
        self.assertTrue(resume["stall_pokes"][0]["agent_answers"])
        self.assertTrue(resume["woken_by_a_key_press"])
        # Before that key press: where the virtual processors were (report 5.24), and not for any other start.
        self.assertEqual({m["machine"] for m in run.lines("monitor")}, {"pc-state-resume-a"})
        keys = [k["machine"] for k in run.lines("keys") if isinstance(k, dict)]
        before = {m["keys_before"] for m in run.lines("monitor")}
        self.assertEqual(before, {len(run.lines("keys")) - len(keys) + keys.index("pc-state-resume-a")})
        self.assertEqual([p["pc"] for p in resume["stall_cpu"]["vcpus"]["1"]], ["fffff80000123450"] * 2)
        self.assertFalse(resume["stall_cpu"]["agent_answers_after"])
        kept = (run.out / "sessions" / "state-resume-a" / "stall-cpu-2.txt").read_text()
        self.assertIn("RIP=fffff80000123450", kept)
        self.assertNotIn("XMM", kept)
        self.assertNotIn("stall_cpu", fast)
        # Which entry that start went through, and what runs before Windows' boot manager: nothing.
        entry = resume["firmware_entry"]
        self.assertEqual((entry["number"], entry["program"], entry["optional_data"]),
                         ("00D0", "\\EFI\\Microsoft\\Boot\\bootmgfw.efi", "none"))
        self.assertIn("with nothing in between", entry["chain"])
        # Woken, then the full shutdown: 1271 on the locked Windows, asked again with /f.
        self.assertEqual(resume["locked_at_end"]["first_answer"]["exit"], 1271)
        self.assertEqual([k["machine"] for k in run.lines("keys") if isinstance(k, dict)].count("pc-state-resume-a"), 1)
        # Screens while the hybrid shutdown and the resume were waited for (every 30 s; the first at once).
        for tag, what in (("state-fast-a", "hybrid"), ("state-resume-a", "resume")):
            screens = [json.loads(line) for line in
                       (run.out / "sessions" / tag / "wait-screens.jsonl").read_text().splitlines()]
            self.assertIn(what, [s["waiting_for"] for s in screens], tag)
            self.assertIn("qemu_cpu_s", screens[0])
        a = run.results()["scenarios"]["states-a"]
        self.assertEqual(a["forced_off"], ["state-fast-a"])
        self.assertIn("cleaning_start", a)
        self.assertEqual(a["cleaning_start"]["start"], "state-clean-a")
        self.assertTrue(a["ends_clean"])

    def test_swap_is_refused_when_windows_is_not_clean(self):
        run = self.make({"shutdown_ignored": ["pc-state-clean-a", "pc-native-swap-clean"],
                         "power_button_ignored": ["pc-state-clean-a", "pc-native-swap-clean"],
                         "never_ready": ["pc-state-resume-a"]})
        for name in ("install", "native0", "native0b", "states-a", "swap", "states-b", "locked-guest", "final"):
            self.assertEqual(run.phase(name), 0)
        results = run.results()
        self.assertFalse(results["scenarios"]["states-a"]["ends_clean"])
        swap = results["scenarios"]["swap"]
        self.assertEqual(swap["cleaning_start"]["start"], "native-swap-clean")
        self.assertTrue(swap["result"].startswith("refused: Windows is not shut down cleanly"))
        self.assertNotIn("write", swap)
        self.assertTrue(results["scenarios"]["states-b"]["not_run"].startswith("not started: the order was not swapped"))
        self.assertIn("not_run", results["scenarios"]["locked-guest"]["locked_guest"])
        # What did no work does not say "ran" (run 48697718409 said it of both), and its step still exits 0.
        phases = results["phases"]
        self.assertTrue(phases["swap"]["status"].startswith("refused: Windows is not shut down cleanly"), phases["swap"])
        self.assertIn("forced off: True", phases["swap"]["status"])
        self.assertEqual(phases["states-b"]["status"], "not run")
        self.assertTrue(phases["states-b"]["reason"].startswith("not started: the order was not swapped"))
        self.assertTrue(phases["locked-guest"]["status"].startswith("not run: Windows was not left shut down cleanly"))
        # QEMU ended under the resume without saying why: not a stall, and not something Windows did.
        self.assertEqual((phases["states-a"]["status"], phases["final"]["status"]), ("not done: resume", "ran"))
        self.assertEqual(phases["swap"]["parts"][0]["result"].split(":")[0], "not done")
        # The table: no transport word that reads as a result, and nothing claimed about what was not tested.
        markdown = (run.out / "results.md").read_text()
        self.assertIn("Progress reports to GitHub (not the phase's result)", markdown)
        self.assertNotIn("| accepted |", markdown.split("## Phases", 1)[1].split("\n## ", 1)[0])
        row = next(line for line in markdown.splitlines() if line.startswith("| states-a | 00D0 |"))
        self.assertIn("| never (given up after", row)
        self.assertIn("| not tested: no resumed Windows was asked to shut down |", row)
        from dualrunlib import ovmfvars
        self.assertEqual(ovmfvars.boot_entries((run.work / "vm" / "vars-pc.fd").read_bytes())["boot_order"][0], "00D0")

    def test_swap_whose_start_fails_puts_the_order_back(self):
        run = self.make({"never_ready": ["pc-native-swap"]})
        for name in ("install", "native0", "native0b", "states-a", "swap", "states-b"):
            self.assertEqual(run.phase(name), 0)
        results, state = run.results(), run.state()
        swap = results["scenarios"]["swap"]
        self.assertTrue(swap["restore"]["restored"])
        self.assertTrue(swap["result"].endswith("states-b is not run"))
        self.assertEqual(state["swap"]["stage"], "restored")
        self.assertIn("not_run", results["scenarios"]["states-b"])
        from dualrunlib import ovmfvars
        self.assertEqual(ovmfvars.boot_entries((run.work / "vm" / "vars-pc.fd").read_bytes())["boot_order"][0], "00D0")

    def test_locked_guest_that_never_reached_its_lock_screen_did_no_work(self):
        run = self.make({"never_ready": ["guest-locked-guest"]})
        for name in ("install", "native0", "native0b", "locked-guest"):
            self.assertEqual(run.phase(name), 0)
        self.assertEqual(run.results()["phases"]["locked-guest"]["status"],
                         "not run: the guest did not reach the agent, so it was never at its lock screen")

    # -- parts, silence, the resume matrix (report 5.27) --------------------------------------

    def parts(self, run: Run, phase: str) -> dict:
        return {p["name"]: p for p in run.results()["phases"][phase]["parts"]}

    def outcome(self, run: Run, selected: str) -> tuple[int, str]:
        done = subprocess.run([sys.executable, "-I", str(CI / "outcome.py"), "--results", str(run.out / "results.json"),
                               "--selected", selected], capture_output=True, text=True, timeout=30)
        return done.returncode, done.stdout

    def test_a_silent_agent_costs_one_recovery_not_the_scenario(self):
        # Run 51222898415: the start after the Fast Startup shutdown ran, its agent silent. The hibernation and the
        # resume must be measured all the same.
        run = self.make({"silent": ["pc-state-after-fast-a"], "separating_wait": 0.5, "native_wait": 0.5})
        for name in ("install", "native0", "native0b", "states-a"):
            self.assertEqual(run.phase(name), 0)
        results, parts = run.results(), self.parts(run, "states-a")
        self.assertEqual({n: p["result"] for n, p in parts.items()}, {n: "done" for n in parts})
        self.assertEqual(results["phases"]["states-a"]["status"], "ran")
        self.assertIn("at the second try, after a silent agent", parts["start-after-fast-startup"]["why"])
        self.assertIn("sessions/state-after-fast-again-a/", parts["start-after-fast-startup"]["evidence"])
        tags = [s["tag"] for s in results["sessions"]]
        self.assertEqual(tags[tags.index("state-after-fast-a"):],
                         ["state-after-fast-a", "state-recovery-start-after-fast-startup-a", "state-fast-for-the-next-a",
                          "state-after-fast-again-a", "state-resume-a"])
        silent = next(s for s in results["sessions"] if s["tag"] == "state-after-fast-a")["no_agent"]
        self.assertEqual((silent["state"], silent["evidence"]["screen_unchanged"]), ("running, agent silent", False))
        a = results["scenarios"]["states-a"]
        self.assertEqual([(r["worked"], r["agent_log"]) for r in a["recoveries"]],
                         [(True, ["2026-12-10T00:00:00Z pid 1 started"])])
        # What the power button saved goes under its own name.
        self.assertEqual([(s["start"], s["refused"]) for s in a["saved_by_the_power_button"]], [("state-after-fast-a", True)])
        self.assertIn("| after state-after-fast-a: refused |", (run.out / "results.md").read_text())
        self.assertEqual(self.outcome(run, "install,native0,native0b,states-a")[0], 0)

    def test_an_agent_silent_twice_is_not_done_and_the_scenario_goes_on(self):
        run = self.make({"silent": ["pc-state-after-fast-a", "pc-state-after-fast-again-a", "pc-state-hibernate-a",
                                    "pc-state-hibernate-again-a"], "separating_wait": 0.5, "native_wait": 0.5})
        for name in ("install", "native0", "native0b", "states-a"):
            self.assertEqual(run.phase(name), 0)
        parts = self.parts(run, "states-a")
        for name in ("start-after-fast-startup", "hibernate"):
            self.assertTrue(parts[name]["result"].startswith("not done: agent silent twice"), parts[name])
        self.assertEqual((parts["resume"]["asked"], parts["resume"]["result"]),
                         (True, "not done: the hibernation before it was not done"))
        self.assertEqual(run.results()["phases"]["states-a"]["status"],
                         "not done: start-after-fast-startup, hibernate, resume")
        record = run.results()["scenarios"]["states-a"]
        self.assertNotIn("hibernation_refused", record)             # no hibernation was asked for
        self.assertEqual(len(record["recoveries"]), 2)              # one per part, never more
        code, said = self.outcome(run, "states-a")
        self.assertEqual(code, 1)
        self.assertIn("- states-a, part hibernate: not done: agent silent twice", said)
        self.assertIn("| states-a | prepare | yes | done |", said)

    def test_a_stalled_resume_is_a_measurement(self):
        run = self.make({"dead": ["pc-state-resume-a"], "power_button_ignored": ["pc-state-resume-a"], "separating_wait": 0.5})
        for name in ("install", "native0", "native0b", "states-a"):
            self.assertEqual(run.phase(name), 0)
        parts = self.parts(run, "states-a")
        self.assertEqual(parts["resume"]["result"], "failed")
        self.assertIn("stalled", parts["resume"]["why"])
        self.assertFalse(parts["shutdown-after-resume"]["asked"])
        self.assertEqual(run.results()["phases"]["states-a"]["status"], "ran")
        self.assertNotIn("recoveries", run.results()["scenarios"]["states-a"])
        self.assertEqual(self.outcome(run, "states-a")[0], 0)

    def test_native0_with_a_silent_agent_is_started_once_more(self):
        run = self.make({"silent": ["pc-native-0"], "native_wait": 0.5})
        for name in ("install", "native0"):
            self.assertEqual(run.phase(name), 0)
        self.assertEqual(run.results()["phases"]["native0"]["status"], "ran")
        self.assertEqual([s["tag"] for s in run.results()["sessions"]], ["install", "native-0", "native-0-again"])
        self.assertTrue(run.state()["windows_ok"])

    def matrix(self, knobs=None, attempts=4, first="tur", before=("install", "native0"), history="cold") -> Run:
        run = self.make(dict({"matrix_wait": 0.5, "native_wait": 0.5}, **(knobs or {})), matrix=[attempts, first, history])
        for name in before:
            self.assertEqual(run.phase(name), 0)
        self.code = run.phase("resume-matrix")
        return run

    def order(self, run: Run) -> list:
        from dualrunlib import ovmfvars
        return ovmfvars.boot_entries((run.work / "vm" / "vars-pc.fd").read_bytes())["boot_order"]

    def test_matrix_that_works(self):
        from dualrunlib import ovmfvars
        run = self.matrix()
        self.assertEqual(self.code, 0, run.stdout[-3000:])
        record = json.loads((run.out / "matrix.json").read_text())
        self.assertEqual([(r["order"], r["outcome"], r["boot_type"], r["image_verified"], r["cold_boot_type"])
                          for r in record["rows"]],
                         [(o, "resumed", "0x2", True, "0x0") for o in ("TUR first", "Windows first") * 2])
        self.assertEqual([r["boot_order"][0] for r in record["rows"]], ["00D0", "0003"] * 2)
        self.assertEqual({tuple(r["firmware_loaded"]) for r in record["rows"]}, {("00D0", "00D0"), ("0003", "0003")})
        self.assertEqual({(r["image"]["written_by"], r["image"]["resume_element"]) for r in record["rows"]},
                         {("shutdown /h", True)})
        self.assertEqual(record["reading"]["verdict"], "no failure")
        self.assertEqual({n: p["result"] for n, p in self.parts(run, "resume-matrix").items()},
                         {n: "done" for n in ("setup", "tur-first", "windows-first", "boot-order-restored")})
        # The order as it was at entry, and the entry that this phase had written is gone.
        self.assertEqual(self.order(run), ["0003", "0002", "0000"])
        self.assertNotIn("Boot00D0", ovmfvars.current((run.work / "vm" / "vars-pc.fd").read_bytes()))
        self.assertEqual(run.phase("final"), 0)
        self.assertFalse(run.results()["scenarios"]["final"]["follows_a_power_cut"])
        self.assertEqual(self.outcome(run, "install,native0,resume-matrix,final")[0], 0)
        self.assertIn("Resume matrix", run.lines("api")[-1]["body"]["output"]["summary"]
                      + "".join(r["body"]["output"]["summary"] for r in run.lines("api")))
        guard = subprocess.run([sys.executable, "-B", str(CI / "artifact-guard.py"), str(run.out)], capture_output=True, text=True)
        self.assertIn("artifact guard: 0 file(s) removed", guard.stdout)
        self.assertIn("## The resume matrix", (run.out / "results.md").read_text())
        self.assert_no_secrets(run)

    def test_matrix_where_turs_order_stalls(self):
        dead = [f"pc-matrix-{n:02d}-resume" for n in (2, 4, 6, 8)]
        run = self.matrix({"dead": dead, "power_button_ignored": dead}, attempts=8, first="windows",
                          before=("install", "native0", "native0b"))
        record = json.loads((run.out / "matrix.json").read_text())
        self.assertEqual([r["outcome"] for r in record["rows"]], ["resumed", "stalled"] * 4)
        self.assertEqual([len(r.get("cleaning_starts", [])) for r in record["rows"]], [0, 1] * 4)
        self.assertTrue(all(c["clean"] for r in record["rows"] for c in r.get("cleaning_starts", [])))
        self.assertEqual((record["reading"]["verdict"], record["reading"]["fisher"]["one_sided"]),
                         ("TUR's order fails more", 0.01429))
        self.assertIn("sessions/matrix-02-resume/", record["rows"][1]["files"])
        self.assertTrue((run.out / "sessions" / "matrix-02-resume" / "stall-cpu-2.txt").exists())
        self.assertEqual(run.results()["phases"]["resume-matrix"]["status"], "ran")
        self.assertEqual(self.order(run)[0], "00D0")                # native0b's order is the one at entry

    def test_matrix_other_outcomes_and_too_few(self):
        # 1: the image discarded, a fresh start. 2: a silent agent at the cold start, once: recovered. 3: silent at the
        # resume, and Windows logged nothing of it: not done. 4: the cold start silent twice: not done.
        run = self.matrix({"fresh": ["pc-matrix-01-resume"], "logs_nothing": ["pc-matrix-03-resume"], "silent": [
            "pc-matrix-02-cold", "pc-matrix-03-resume", "pc-matrix-04-cold", "pc-matrix-04-cold-again"]})
        self.assertEqual(self.code, 0)
        rows = json.loads((run.out / "matrix.json").read_text())["rows"]
        self.assertEqual([r["outcome"].split(":")[0] for r in rows], ["fresh start", "resumed", "not done", "not done"])
        self.assertEqual((rows[0]["boot_type"], rows[0]["image_afterwards"]["state"]), ("0x0", "none"))
        self.assertEqual(len(rows[1]["recoveries"]), 1)
        self.assertIn("no evidence of a stall", rows[2]["outcome"])
        self.assertEqual(rows[2]["why"], "Windows logged no boot type for this power-on")
        self.assertIn("agent silent twice", rows[3]["outcome"])
        self.assertEqual(run.results()["phases"]["resume-matrix"]["status"], "not done: tur-first, windows-first")
        self.assertEqual(run.results()["scenarios"]["resume-matrix"]["matrix"]["reading"]["verdict"], "not enough")
        code, said = self.outcome(run, "resume-matrix")
        self.assertEqual(code, 1)
        self.assertIn("1 of 2 power-ons from a saved session measured, 2 needed", said)
        self.assertEqual(self.order(run), ["0003", "0002", "0000"])

    def test_matrix_gives_up_when_nothing_is_measured_and_when_time_is_short(self):
        silent = [f"pc-matrix-{n:02d}-cold{again}" for n in range(1, 9) for again in ("", "-again")]
        run = self.matrix({"silent": silent}, attempts=8)
        record = json.loads((run.out / "matrix.json").read_text())
        self.assertEqual(len(record["rows"]), 3)
        self.assertIn("3 attempts in a row measured nothing", record["stopped"])
        run = self.matrix({"matrix_total": 5})
        record = json.loads((run.out / "matrix.json").read_text())
        self.assertEqual(record["rows"], [])
        self.assertIn("the time budget", record["stopped"])
        self.assertEqual(run.results()["phases"]["resume-matrix"]["status"], "not done: tur-first, windows-first")
        self.assertEqual(self.order(run), ["0003", "0002", "0000"])

    def steps(self, row: dict) -> list:
        return [(s["name"], s["result"].split(":")[0]) for s in row["steps"]]

    def test_matrix_with_the_history_of_states(self):
        import matrix
        run = self.matrix(history="fast-startup")
        self.assertEqual(self.code, 0, run.stdout[-3000:])
        record = json.loads((run.out / "matrix.json").read_text())
        self.assertEqual(record["history"], "fast-startup")
        for row in record["rows"]:
            self.assertEqual(self.steps(row), [(n, "done") for n in matrix.STEPS["fast-startup"]])
            self.assertEqual((row["cold_boot_type"], row["fast_startup_boot_type"], row["boot_type"], row["outcome"]),
                             ("0x0", "0x1", "0x2", "resumed"))
            self.assertEqual((row["fast_startup_image"]["state"], row["fast_startup_image"]["written_by"]),
                             ("hibernated", row["fast_startup_image"]["asked"]))
            self.assertEqual((row["image"]["written_by"], row["image_verified"]), ("shutdown /h", True))
            self.assertEqual(len(set(row["firmware_loaded"])), 1)
            self.assertEqual(len(row["firmware_loaded"]), 3)
        self.assertEqual([s["tag"] for s in run.results()["sessions"]][3:6],
                         ["matrix-01-start", "matrix-01-after-fast", "matrix-01-resume"])
        self.assertEqual(run.results()["phases"]["resume-matrix"]["status"], "ran")
        self.assertEqual(self.order(run), ["0003", "0002", "0000"])
        self.assertIn("History of the hibernated session: fast-startup.", (run.out / "results.md").read_text())
        self.assertEqual(run.phase("final"), 0)

    def test_matrix_failures_at_fast_startup_have_their_own_outcome(self):
        # 1: the start from Fast Startup stalls. 2: it starts afresh. 3: the Fast Startup shutdown hangs, power cut.
        # 4: the agent silent once in the start from Fast Startup: recovered, and measured. 5: the resume itself stalls.
        dead = ["pc-matrix-01-after-fast", "pc-matrix-05-resume"]
        run = self.matrix({"dead": dead, "fresh": ["pc-matrix-02-after-fast"], "silent": ["pc-matrix-04-after-fast"],
                           "shutdown_ignored": ["pc-matrix-03-start"],
                           "power_button_ignored": [*dead, "pc-matrix-03-start"]}, attempts=8, history="fast-startup")
        self.assertEqual(self.code, 0, run.stdout[-3000:])
        record = json.loads((run.out / "matrix.json").read_text())
        rows = record["rows"]
        self.assertEqual([r["outcome"].split(":")[0] for r in rows],
                         ["Fast Startup resume failed", "Fast Startup resume failed", "Fast Startup shutdown failed",
                          "resumed", "stalled", "resumed", "resumed", "resumed"])
        self.assertEqual(self.steps(rows[0])[2:], [("fast-startup-shutdown", "done"), ("start-from-fast-startup", "failed"),
                                                   ("hibernate", "not done"), ("power-on", "not done")])
        self.assertEqual(self.steps(rows[2])[2:4], [("fast-startup-shutdown", "failed"), ("start-from-fast-startup", "not done")])
        self.assertEqual(self.steps(rows[4])[4:], [("hibernate", "done"), ("power-on", "failed")])
        self.assertIsNone(rows[0]["image_verified"])                     # no hibernation was asked for
        self.assertEqual(len(rows[3]["recoveries"]), 1)
        self.assertIn("sessions/matrix-04-start-for-the-next/", rows[3]["files"])
        # A stalled start from Fast Startup is cleaned up, and its log read, in its own attempt; after the hung shutdown's
        # power cut (3) the next attempt begins with a cleaning start.
        self.assertEqual(len(rows[0]["boot_types_logged_since_the_fast_startup_shutdown"]), 1)      # the cleaning start's own
        self.assertEqual(rows[0]["fast_startup_image_afterwards"]["state"], "hibernated")
        self.assertEqual([bool(r.get("cleaning_starts")) for r in rows], [True, False, False, True, True, False, False, False])
        parts = self.parts(run, "resume-matrix")                         # 2 counted with TUR's first, 3 with Windows'
        # Report 5.30 counts the power-ons: 1 stalled, 3 none, 5 and 7 two each; 2 fresh, 4 (silent, then by the log), 6, 8.
        self.assertEqual([[p["outcome"].split(":")[0] for p in r["power_ons"]] for r in rows],
                         [["stalled"], ["fresh start"], [], ["resumed"] * 2, ["resumed", "stalled"], *[["resumed"] * 2] * 3])
        self.assertEqual([p["agent"] for p in rows[3]["power_ons"]], ["silent", "answered"])
        pooled = record["pooled"]["counts"]
        self.assertEqual([(pooled[o]["measured"], pooled[o]["not resumed"]) for o in ("TUR first", "Windows first")], [(5, 2), (7, 1)])
        self.assertIn("5 of 8 power-ons from a saved session measured, 6 needed; 2 failed at Fast Startup", parts["tur-first"]["result"])
        self.assertEqual(parts["windows-first"]["result"], "done")
        self.assertEqual(self.outcome(run, "resume-matrix")[0], 1)
        self.assertEqual(self.order(run), ["0003", "0002", "0000"])

    def test_matrix_a_silent_agent_and_the_second_channel(self):
        # 1: silent at the resume, Windows' log says 0x2: counted, and not asked to shut down. 2: silent on the first port
        # at the resume, 3: at the start from Fast Startup: the second port answers and the attempt goes on.
        silent = ["pc-matrix-01-resume", "pc-matrix-02-resume", "pc-matrix-03-after-fast"]
        run = self.matrix({"silent": silent, "second_answers": silent[1:]}, history="fast-startup")
        self.assertEqual(self.code, 0, run.stdout[-3000:])
        record = json.loads((run.out / "matrix.json").read_text())
        rows = record["rows"]
        self.assertEqual([r["outcome"] for r in rows], ["resumed: the agent silent, by Windows' own log"] + ["resumed"] * 3)
        self.assertEqual([r["agent"] for r in rows], ["silent"] + ["answered"] * 3)
        self.assertEqual([r.get("answered_on_the_second_port") for r in rows],
                         [None, ["matrix-02-resume"], ["matrix-03-after-fast"], None])
        self.assertNotIn("recoveries", rows[2])
        self.assertEqual(record["pooled"]["counts"]["TUR first"]["measured"], 4)
        self.assertEqual(record["stop_error_reading"]["table"]["TUR first"]["resumed and answered"], 1)
        session = next(s for s in run.results()["sessions"] if s["tag"] == "matrix-02-resume")
        self.assertTrue(session["second_channel"]["answered"])
        self.assertEqual(session["agent_log"], ["2026-12-10T00:00:00Z pid 1 started"])
        self.assertIsNone(session.get("forced_off"))
        good = run.out / "sessions" / "matrix-02-resume" / "good-cpu.txt"
        self.assertIn("RIP=", good.read_text())
        self.assertNotIn("XMM", good.read_text())
        self.assertIn("1T:R~", (run.out / "matrix.md").read_text())

    def test_a_resumed_agent_is_asked_and_its_log_is_read_whole(self):
        import experiment
        self.assertTrue(9 < experiment.RESUME_FIRST_ASK_S < 31)     # after every stall seen, before the fastest return seen
        long_log = "\n".join(f"line {n} " + "x" * 90 for n in range(60))
        run = self.matrix({"asked_only": ["pc-matrix-01-resume"], "first_ask": -1, "agent_log": long_log}, history="fast-startup")
        self.assertEqual(self.code, 0, run.stdout[-3000:])
        sessions = {s["tag"]: s for s in run.results()["sessions"]}
        self.assertEqual(sessions["matrix-01-resume"]["hello"], {"ev": "resumed"})
        self.assertLess(sessions["matrix-01-resume"]["agent_first_asked_at_s"], 5)
        # Every attempt's first start and every answered resume, not only the cleaning starts; and all 60 lines.
        for tag in [f"matrix-{n:02d}-{name}" for n in range(1, 5) for name in ("start", "resume")]:
            self.assertEqual(len(sessions[tag]["agent_log"]), 60, tag)
        rows = json.loads((run.out / "matrix.json").read_text())["rows"]
        self.assertTrue(all(r["last_shutdown_seconds"] is not None and r["last_shutdown_button"] is None for r in rows))

    CLOCK = "today,hyperv-one-port,today-one-port,hyperv"

    def clock(self, knobs=None, attempts=8, conditions=CLOCK) -> Run:
        run = self.make(dict({"matrix_wait": 0.5, "native_wait": 0.5}, **(knobs or {})),
                        matrix=[attempts, "tur", "fast-startup"], clock=conditions)
        for name in ("install", "native0"):
            self.assertEqual(run.phase(name), 0)
        self.code = run.phase("resume-matrix")
        return run

    def test_clock_run_that_works(self):
        import clock
        run = self.clock()
        self.assertEqual(self.code, 0, run.stdout[-3000:])
        record = json.loads((run.out / "clock.json").read_text())
        planned = clock.plan(self.CLOCK.split(","), 8)
        self.assertEqual([(r["condition"], r["outcome"], r["boot_type"]) for r in record["rows"]], [(c, "resumed", "0x1") for c in planned])
        self.assertTrue(all(self.steps(r) == [(n, "done") for n in clock.STEPS] for r in record["rows"]))
        # Every start of an attempt ran on its condition's machine, and the starts around them on today's.
        machines = {m["name"]: m for m in run.lines("machines")}
        for r in record["rows"]:
            for start in ("start", "after-fast"):
                m = machines[f"pc-clock-{r['attempt']:02d}-{start}"]
                self.assertEqual((bool(m["hyperv"]), m["second_port"], m["cpu_extra"]),
                                 ("hyperv" in r["condition"], "one-port" not in r["condition"], None))
        self.assertEqual((machines["pc-matrix-setup"]["hyperv"], machines["pc-matrix-setup"]["second_port"]), ([], True))
        self.assertEqual(machines["pc-clock-probe"]["cpu_extra"], "migratable=no,invtsc=on")
        self.assertEqual({(r["condition"].split("-")[0], r["clock_line_cold_per_s"], r["clock_line_return_per_s"]) for r in record["rows"]},
                         {("today", 1000.0, 1000.0), ("hyperv", 0.0, 0.0)})
        self.assertEqual([f["verdict"] for f in record["reading"]["factors"]], ["no stall anywhere"] * 2)
        self.assertEqual({n: p["result"] for n, p in self.parts(run, "resume-matrix").items()},
                         {n: "done" for n in ("setup", *self.CLOCK.split(","))})
        # No hibernation, the firmware's boot order untouched, no matrix, nothing left behind.
        self.assertEqual(self.order(run), ["0003", "0002", "0000"])
        self.assertFalse((run.out / "matrix.json").exists())
        self.assertNotIn("left_not_shut_down", run.state())
        self.assertEqual(run.phase("final"), 0)
        final = next(m for m in run.lines("machines") if m["name"] == "pc-native-final")
        self.assertEqual((final["hyperv"], final["second_port"]), ([], False))
        self.assertEqual(self.outcome(run, "install,native0,resume-matrix,final")[0], 0)
        self.assertIn("## The clock run", (run.out / "results.md").read_text())
        guard = subprocess.run([sys.executable, "-B", str(CI / "artifact-guard.py"), str(run.out)], capture_output=True, text=True)
        self.assertIn("artifact guard: 0 file(s) removed", guard.stdout)
        self.assert_no_secrets(run)

    def test_clock_run_with_stalls_and_silent_agents(self):
        # 1 today: stalled. 2 hyperv-one-port: the agent silent, Windows' log says 0x1. 3 hyperv: stalled. 4 today-one-port:
        # a fresh start. 5 hyperv-one-port: the cold start silent, given up.
        dead = ["pc-clock-01-after-fast", "pc-clock-03-after-fast"]
        run = self.clock({"dead": dead, "power_button_ignored": dead, "silent": ["pc-clock-02-after-fast", "pc-clock-05-start"],
                          "fresh": ["pc-clock-04-after-fast"]})
        self.assertEqual(self.code, 0, run.stdout[-3000:])
        record = json.loads((run.out / "clock.json").read_text())
        rows = record["rows"]
        self.assertEqual([r["condition"] for r in rows[:5]], ["today", "hyperv-one-port", "hyperv", "today-one-port", "hyperv-one-port"])
        self.assertEqual([r["outcome"].split(":")[0] for r in rows], ["stalled", "resumed", "stalled", "fresh start", "not done", *["resumed"] * 3])
        self.assertEqual(rows[0]["processors"], {"1": "running in a short loop"})
        # The cleaning start ran on the machine whose session it may take up.
        machines = {m["name"]: m for m in run.lines("machines")}
        self.assertTrue(machines["pc-clock-03-clean"]["hyperv"])
        self.assertFalse(machines["pc-clock-01-clean"]["hyperv"])
        self.assertTrue(all(c["clean"] for r in rows for c in r.get("cleaning_starts", [])))
        by = {f["name"]: f for f in record["reading"]["factors"]}
        self.assertEqual((by["clock hyperv"]["stalled"], by["clock hyperv"]["verdict"]), (1, "does not avoid it"))
        self.assertIn("not worth doing: a stall happened", record["reading"]["long_run"])
        self.assertEqual(by["no second port"]["stalled"], 0)
        self.assertEqual(self.parts(run, "resume-matrix")["hyperv-one-port"]["result"].split(":")[0], "not done")
        self.assertEqual(self.outcome(run, "resume-matrix")[0], 1)

    def test_clock_run_gives_up_a_condition_and_keeps_its_time(self):
        run = self.clock({"silent": [f"pc-clock-{n:02d}-start" for n in range(1, 13)
                                     if n in (2, 4, 6, 8, 10, 12)]}, attempts=12, conditions="today,hyperv")
        record = json.loads((run.out / "clock.json").read_text())
        self.assertEqual(sum(len([r for r in record["rows"] if r["condition"] == c]) for c in ("today", "hyperv")), len(record["rows"]))
        self.assertTrue(all(v.startswith("2 attempts in a row measured nothing") for v in record["dropped"].values()))
        run = self.clock({"clock_total": 5})
        record = json.loads((run.out / "clock.json").read_text())
        self.assertEqual(record["rows"], [])
        self.assertIn("the time budget", record["stopped"])
        self.assertIn("not done", run.results()["phases"]["resume-matrix"]["status"])

    def test_without_the_clock_input_the_matrix_is_as_it_was(self):
        run = self.clock(conditions="", attempts=4)
        self.assertEqual(self.code, 0)
        self.assertTrue((run.out / "matrix.json").exists())
        self.assertFalse((run.out / "clock.json").exists())
        self.assertFalse(any(m["hyperv"] or m["cpu_extra"] for m in run.lines("machines") if m["name"].startswith("pc-")))

    def test_matrix_stop_errors_make_the_run_red_and_do_not_stop_it(self):
        crash = ["pc-matrix-02-resume", "pc-matrix-03-resume", "pc-matrix-04-start"]
        run = self.matrix({"stop_error": crash}, history="fast-startup")
        self.assertEqual(self.code, 1)
        record = json.loads((run.out / "matrix.json").read_text())
        self.assertEqual(len(record["rows"]), 4)
        self.assertEqual([[(e["code"], e["after"], e["restarted_by_itself"]) for e in r.get("stop_errors", [])] for r in record["rows"]],
                         [[], *[[("0x0000003b", "hibernation", True)]] * 2, [("0x0000003b", "another start (start)", True)]])
        self.assertEqual(record["rows"][1]["stop_errors"][0]["module_from"], "Windows logged no module")
        self.assertEqual([record["stop_error_reading"]["table"][o]["stop error"] for o in ("TUR first", "Windows first")], [1, 1])
        self.assertEqual(record["stop_error_reading"]["not_after_a_resume_from_hibernation"], 1)
        phase = run.results()["phases"]["resume-matrix"]
        self.assertIn("stop error in attempt 2, 3, 4 of 4", phase["status"])
        self.assertTrue(all(p["result"] == "done" for p in phase["parts"]))
        self.assertEqual(self.order(run), ["0003", "0002", "0000"])
        self.assertEqual(run.phase("final"), 0)                         # and the phase after it still runs
        code, said = self.outcome(run, "install,native0,resume-matrix,final")
        self.assertEqual(code, 1)
        self.assertIn("stop error in attempt 2, 3, 4", said)
        self.assertIn("2W:R!", (run.out / "results.md").read_text())

    def test_the_second_port_is_there_for_the_matrix_only(self):
        from dualrunlib import qemu
        import winvm
        base = {"code": "c", "vars": "v", "disk": {"path": "d"}, "qmp": "q", "serial": "s"}
        self.assertEqual(qemu.build(base).count("-serial"), 1)
        built = qemu.build(dict(base, serial2="/r/serial2.sock"))
        self.assertEqual([built[i + 1] for i, a in enumerate(built) if a == "-serial"], ["chardev:agent", "chardev:agent2"])
        with tempfile.TemporaryDirectory() as folder:
            one, two = (winvm.Machine("m", dict(base, **more), pathlib.Path(folder), pathlib.Path(folder))
                        for more in ({}, {"second_channel": True}))
            self.assertEqual((one.agent2, "serial2" in one.cfg, len(one.agents)), (None, False, 1))
            self.assertEqual((pathlib.Path(two.cfg["serial2"]).name, len(two.agents), "second_channel" in two.cfg), ("serial2.sock", 2, False))
            for agent in (*one.agents, *two.agents):
                agent.log.close()
        run = self.matrix({}, attempts=4)
        self.assertEqual(run.phase("final"), 0)
        ports = {m["name"]: m["second_port"] for m in run.lines("machines")}
        self.assertEqual({n for n, there in ports.items() if not there}, {"pc-install", "pc-native-0"})
        self.assertTrue(ports["pc-native-final"])

    def test_the_agent_script_is_whole(self):
        # No PowerShell here: brackets outside strings and comments balance, and what the harness relies on is there.
        # ci/preflight.py has PowerShell's own parser read it on the runner, before the download.
        text = (CI.parent / "guest" / "agent.ps1").read_text()
        code = re.sub(r"'[^'\n]*'|\"(?:[^\"`\n]|`.)*\"|#[^\n]*", "", text)
        for a, b in ("{}", "()", "[]"):
            self.assertEqual(code.count(a), code.count(b), a)
        for said in ("param([string]$PortName = 'COM1')", "Reset-Port 'a write failed'", "'-PortName', 'COM2'", "DiscardOutBuffer"):
            self.assertIn(said, text)
        self.assertLess(text.index("param("), text.index("$prefix ="))

    def test_matrix_stopped_from_outside_is_put_back_by_the_next_phase(self):
        run = self.make({"die_on_start": ["pc-matrix-01-resume"]}, matrix=[4, "tur", "cold"])
        for name in ("install", "native0"):
            self.assertEqual(run.phase(name), 0)
        run.phase("resume-matrix")
        self.assertEqual(self.order(run)[0], "00D0")
        self.assertEqual(run.phase("final"), 0)
        self.assertTrue(run.results()["phases"]["final"]["boot_order_restored"]["restored"])
        self.assertTrue(run.results()["scenarios"]["final"]["follows_a_power_cut"])
        self.assertEqual(self.order(run), ["0003", "0002", "0000"])
        self.assertEqual(self.outcome(run, "resume-matrix")[0], 1)        # no status: never "ran"

    def test_matrix_harness_error_is_recorded_and_the_order_put_back(self):
        run = self.matrix({"crash_on_start": ["pc-matrix-02-cold"]})
        self.assertEqual(self.code, 1)
        rows = json.loads((run.out / "matrix.json").read_text())["rows"]
        self.assertEqual(rows[0]["outcome"], "resumed")
        self.assertIn("harness error", rows[1]["outcome"])
        self.assertEqual(run.state()["left_not_shut_down"], "phase resume-matrix did not finish")
        self.assertEqual(self.order(run), ["0003", "0002", "0000"])
        self.assertEqual(self.outcome(run, "resume-matrix")[0], 1)

    def test_remoteapp_is_never_run(self):
        run = self.make()
        self.assertEqual(run.phase("install"), 0)
        self.assertEqual(run.phase("remoteapp"), 0)
        self.assertTrue(run.results()["scenarios"]["remoteapp"]["not_run"].startswith("excluded"))
        self.assertFalse(any(m["name"].endswith("remoteapp") for m in run.lines("machines")))


class PassTable(unittest.TestCase):
    """summary.py's `states` table: a cell says "not tested" where its precondition never occurred."""

    def test_refusals(self):
        import summary
        cell = lambda **record: summary.refusal_cell(record, "refused", "left")
        self.assertIs(cell(refused=True, left="hibernated"), True)
        self.assertIs(cell(refused=False, left="hibernated"), False)           # the one that must be seen
        self.assertEqual(cell(refused=False, left="empty"), "not tested: no saved session on the disk (empty)")
        self.assertEqual(cell(), "not tested")

    def test_the_shutdown_after_a_resume(self):
        import summary
        cell = lambda **after: summary.locked_cell({"shutdown_after_resume": after})
        power = [{"how": "powerdown", "answer": "sent"}, {"how": "power cut"}]
        self.assertTrue(cell(end_requests=power).startswith("not tested"))        # state-resume-a of run 48697718409
        self.assertTrue(summary.locked_cell({}).startswith("not tested"))
        self.assertIs(cell(end_requests=[{"how": "shutdown", "exit": 1271}], locked_at_end={"x": 1}), True)
        self.assertEqual(cell(end_requests=[{"how": "shutdown", "exit": 0}]), "no (exit 0)")
        self.assertEqual(cell(end_requests=[{"how": "shutdown", "answer": "QEMU exited"}]), "no answer (QEMU exited)")

    def test_the_resume(self):
        import summary
        self.assertEqual(summary.resume_cell({}), "not tested: not started")
        self.assertEqual(summary.resume_cell({"native_resume": {"start_to_agent_s": 40.7}}), 40.7)
        self.assertEqual(summary.resume_cell({"native_resume": {"start_to_agent_s": None, "no_agent": {"after_s": 194.0}}}),
                         "never (given up after 194.0 s)")


class FirmwareVariables(unittest.TestCase):
    """summary.py: "Windows changed a boot variable" and "the firmware's own counter moved" are told apart."""

    COUNTER = "MTC-eb704011-1402-11d3-8e77-00a0c969723b"

    def test_the_counter_and_the_boot_variables(self):
        import summary
        from dualrunlib import ovmfvars
        self.assertEqual(summary.GLOBAL_GUID, str(ovmfvars.GLOBAL))
        # native-0b of run 48697718409: only the counter; the global list is empty.
        entry = {"since": "x", "pc_vars_changed": [], "pc_vars_all_changed": [self.COUNTER]}
        self.assertEqual(summary.changes(entry), "nothing")
        self.assertEqual(summary.other_variables(entry), "PC: the firmware's own counter moved (MTC)")
        # native-0 of that run: Windows' or the firmware's change of the boot entries as well.
        entry = {"since": "x", "pc_vars_changed": ["Boot0001", "BootOrder"], "pc_vars_all_changed": [
            f"Boot0001-{ovmfvars.GLOBAL}", f"BootOrder-{ovmfvars.GLOBAL}", self.COUNTER]}
        self.assertEqual(summary.changes(entry), "PC boot variables: Boot0001, BootOrder")
        self.assertEqual(summary.other_variables(entry), "PC: the firmware's own counter moved (MTC)")

    def test_a_vendors_variable_stands_out(self):
        import summary
        name = "Kernel_X-77fa9abd-0359-4d32-bd60-28f4e78f784b"
        self.assertEqual(summary.other_variables({"pc_vars_all_changed": [name], "guest_vars_all_changed": [self.COUNTER]}),
                         f"PC: OTHER variables changed: {name}; guest: the firmware's own counter moved (MTC)")
        self.assertEqual(summary.other_variables(None), "")


class PreviousEnd(unittest.TestCase):
    """experiment.previous_end: Windows' events read as how the start before ended."""

    def event(self, t, p, i, m=""):
        return {"t": f"2026-12-10T16:{t}.1234567Z", "p": p, "id": i, "m": m}

    def test_readings(self):
        import experiment
        boot = "2026-12-10T16:44:39.5000000Z"
        older = [self.event("30:00", "Kernel-General", 12), self.event("40:19", "Kernel-General", 12)]
        restart = self.event("44:00", "User32", 1074, "The process C:\\Windows\\servicing\\TrustedInstaller.exe has "
                                                     "initiated the restart of computer DUALRUN-PC ... Shutdown Type: restart")
        clean = self.event("44:10", "EventLog", 6006)
        now = [self.event("44:40", "Kernel-General", 12), self.event("44:41", "Kernel-Boot", 27, "The boot type was 0x0.")]
        reading = experiment.previous_end({"boot": boot, "events": older + [restart, clean] + now})
        self.assertEqual(reading["verdict"], "clean, asked: restart")
        self.assertIn("TrustedInstaller", reading["requested"][0])
        self.assertEqual(reading["boot_type"], "The boot type was 0x0.")
        # Only the previous start counts: a 1074 of an earlier start is not this one's.
        early = self.event("35:00", "User32", 1074, "... Shutdown Type: power off")
        self.assertEqual(experiment.previous_end({"boot": boot, "events": [early] + older + [clean] + now})["requested"], [])
        # A power cut: Kernel-Power 41 and EventLog 6008 in this start.
        cut = now + [self.event("44:45", "Kernel-Power", 41), self.event("44:50", "EventLog", 6008)]
        self.assertEqual(experiment.previous_end({"boot": boot, "events": older + cut})["verdict"],
                         "unexpected: EventLog/6008, Kernel-Power/41")
        self.assertEqual(experiment.previous_end({"boot": boot, "events": older + now})["verdict"], "not recorded")
        # This start's own Kernel-General 12 may be stamped a little before Windows' boot time.
        early_now = [self.event("44:36", "Kernel-General", 12)] + now[1:]
        self.assertEqual(experiment.previous_end({"boot": boot, "events": older + [restart, clean] + early_now})["verdict"],
                         "clean, asked: restart")
        self.assertTrue(experiment.previous_end({"events": []})["verdict"].startswith("not known"))


class PreviousEndRealRecords(unittest.TestCase):
    """previous_end against Windows' own end records of run 48619184277 (ci/fixtures)."""

    @classmethod
    def setUpClass(cls):
        import experiment
        cls.ex = experiment
        cls.records = json.loads(FIXTURES.read_text())["records"]

    def read(self, tag):
        record = self.records[tag]
        return self.ex.previous_end(record, now=self.ex.parse_utc(record["now"]))

    def test_after_a_full_shutdown_by_shutdown_exe(self):
        reading = self.read("native-1")
        self.assertEqual(reading["verdict"], "clean, asked: shut down")       # was "clean, asked: other"
        self.assertEqual(reading["this_start"], "start")
        self.assertIn("shutdown.exe", reading["requested"][0])

    def test_after_the_fast_startup_shutdown(self):
        reading = self.read("state-after-fast")
        self.assertEqual(reading["this_start"], "resume from Fast Startup (boot type 0x1)")
        self.assertEqual(reading["verdict"], "Fast Startup shutdown, asked: power off")
        self.assertEqual(reading["boot_type"], "The boot type was 0x1.")
        self.assertTrue(reading["sleep_recorded"])
        self.assertFalse(reading["clean_stop_recorded"])

    def test_after_hibernation(self):
        reading = self.read("state-resume")
        self.assertEqual(reading["this_start"], "resume from hibernation (boot type 0x2)")
        self.assertEqual(reading["verdict"], "hibernation")
        self.assertEqual(reading["requested"], [])
        self.assertEqual(reading["boot_type"], "The boot type was 0x2.")

    def test_after_the_power_cut(self):
        reading = self.read("native-final")
        self.assertEqual(reading["verdict"], "unexpected: EventLog/6008, Kernel-Power/41")
        self.assertEqual(reading["requested"], [])     # run 48619184277 quoted the Fast Startup request here
        self.assertEqual(reading["this_start"], "start")

    def test_events_after_the_reading_are_dropped(self):
        for tag in self.records:
            reading = self.read(tag)
            self.assertTrue(any("2026-12-11T02:53:14" in e for e in reading["dropped_as_after_reading"]), tag)
        # Without the moment of reading, the Setup-era start dated after the run is the newest start: the
        # resume is then read wrongly, which is why the moment is read with the record (END_REASONS' `now`).
        record = self.records["state-resume"]
        blind = self.ex.previous_end({"boot": record["boot"], "events": record["events"]})
        self.assertNotEqual(blind["verdict"], "hibernation")
        self.assertTrue(blind["this_start"].startswith("start (its own record not found"))

    def test_request_kinds(self):
        kind = self.ex.request_kind
        self.assertEqual(kind("The process C:\\WINDOWS\\system32\\shutdown.exe (PC) has initiated the shutdown of "
                              "computer PC on behalf of user PC\\tester ... Shutdown Type: shutdown Comment:"), "shut down")
        self.assertEqual(kind("... winlogon.exe ... has initiated the power off of computer ... Shutdown Type: power off"),
                         "power off")
        self.assertEqual(kind("... TrustedInstaller.exe has initiated the restart of computer ... Shutdown Type: restart"),
                         "restart")
        self.assertEqual(kind("something else"), "other")


class TurEntry(unittest.TestCase):
    """write_tur_entry and tur_entry_status on a real-format store (make_store)."""

    def setUp(self):
        import experiment
        self.ex = experiment
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="tur-entry-test-"))
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.store = self.tmp / "vars.fd"
        self.store.write_bytes(make_store())

    def test_written_first_and_read_back(self):
        from dualrunlib import ovmfvars
        before = self.store.read_bytes()
        record = self.ex.write_tur_entry(self.store, ESP)
        self.assertTrue(record["written"], record)
        self.assertEqual((record["number"], record["boot_order_before"], record["boot_order_after"]),
                         ("00D0", ["0003", "0002", "0000"], ["00D0", "0003", "0002", "0000"]))
        entries = ovmfvars.boot_entries(self.store.read_bytes())["entries"]
        self.assertEqual(entries["00D0"], {"description": "Fedora", "path": f"HD(1,GPT,{ESP['part_guid']})/"
                                                                          "\\EFI\\Microsoft\\Boot\\bootmgfw.efi"})
        old, new = ovmfvars.current(before), ovmfvars.current(self.store.read_bytes())
        self.assertEqual({k for k in new if new[k] != old.get(k)}, {"Boot00D0", "BootOrder"})
        status = self.ex.tur_entry_status(self.ex.Experiment.vars_digest(self.store), dict(record, stage="written"))
        self.assertEqual({k: status[k] for k in ("exists", "same_value", "position", "of", "first")},
                         {"exists": True, "same_value": True, "position": 0, "of": 4, "first": "00D0 Fedora"})
        self.assertFalse((self.tmp / "vars.fd.new").exists())

    def test_a_full_store_is_left_as_it_was(self):
        from dualrunlib import ovmfvars
        data = bytearray(self.store.read_bytes())
        try:
            for n in range(10000):
                ovmfvars.set_variable(data, f"FILL{n}", b"\0" * 256)
        except ovmfvars.VarsError:
            pass
        self.store.write_bytes(data)
        record = self.ex.write_tur_entry(self.store, ESP)
        self.assertFalse(record["written"])
        self.assertIn("full", record["error"])
        self.assertEqual(self.store.read_bytes(), bytes(data))
        other = self.tmp / "not-a-store.fd"
        other.write_bytes(b"\0" * 512)
        self.assertIn("no variable store", self.ex.write_tur_entry(other, ESP)["error"])
        self.assertEqual(other.read_bytes(), b"\0" * 512)

    def test_a_bad_read_back_is_put_back(self):
        original = self.store.read_bytes()
        with mock.patch.object(self.ex, "verify_tur_entry", side_effect=[[], ["Boot00D0 is not first in BootOrder"]]):
            record = self.ex.write_tur_entry(self.store, ESP)
        self.assertFalse(record["written"])
        self.assertTrue(record["put_back"])
        self.assertIn("not as intended when read back", record["error"])
        self.assertEqual(self.store.read_bytes(), original)

    def test_boot_order_swap_written_and_refused(self):
        # Phase swap's writer (report 5.22): the new order must hold exactly the old entries; nothing else changes.
        from dualrunlib import ovmfvars
        self.assertTrue(self.ex.write_tur_entry(self.store, ESP)["written"])
        before = self.store.read_bytes()
        bad = self.ex.write_boot_order(self.store, ["0003", "00D0", "0002"])          # 0000 dropped
        self.assertFalse(bad["written"])
        self.assertIn("exactly the old one's entries", bad["error"])
        self.assertEqual(self.store.read_bytes(), before)
        record = self.ex.write_boot_order(self.store, ["0003", "00D0", "0002", "0000"])
        self.assertTrue(record["written"], record)
        old, new = ovmfvars.current(before), ovmfvars.current(self.store.read_bytes())
        self.assertEqual({k for k in set(old) | set(new) if old.get(k) != new.get(k)}, {"BootOrder"})
        self.assertEqual(ovmfvars.boot_entries(self.store.read_bytes())["boot_order"], ["0003", "00D0", "0002", "0000"])
        with mock.patch.object(self.ex.ovmfvars, "current", side_effect=[ovmfvars.current(self.store.read_bytes()),
                                                                          {}, {}]):
            put_back = self.ex.write_boot_order(self.store, ["00D0", "0003", "0002", "0000"])
        self.assertFalse(put_back["written"])

    def test_status_when_windows_renumbers_or_drops_it(self):
        digest = {"boot": {"boot_order": ["0001", "0003"], "entries": {
            "0001": {"description": "Windows Boot Manager"}, "0003": {"description": "Windows Boot Manager"},
            "0004": {"description": "Fedora"}}}, "variables": {"Boot0001": "a", "Boot0003": "b", "Boot0004": "c"}}
        status = self.ex.tur_entry_status(digest, {"number": "00D0", "value_sha256": "c", "description": "Fedora"})
        self.assertEqual((status["exists"], status["position"], status["same_description_also_in"]),
                         (False, None, ["0004"]))
        self.assertIsNone(self.ex.tur_entry_status(digest, None))
        self.assertIsNone(self.ex.tur_entry_status({"error": "x"}, {"number": "00D0"}))


class BootConfiguration(unittest.TestCase):
    """dualrunlib/bcd: element values as text, and the listing the boot-state snapshot keeps."""

    def test_elements_and_listing(self):
        from dualrunlib import bcd
        utf16 = lambda text: text.encode("utf-16-le").hex()
        self.assertEqual(bcd.element_text("12000004", utf16("Windows Boot Manager\0")), "Windows Boot Manager")
        order = utf16("{9DEA862C-5CDD-4E70-ACC1-F32B344D4795}\0{11111111-0000-0000-0000-000000000001}\0\0")
        self.assertEqual(bcd.element_text("24000001", order),
                         ["{9dea862c-5cdd-4e70-acc1-f32b344d4795}", "{11111111-0000-0000-0000-000000000001}"])
        self.assertIsNone(bcd.element_text("25000004", "1e00000000000000"))      # an integer: not text
        self.assertIsNone(bcd.element_text("zz", "00"))
        store = {"objects": {
            bcd.FWBOOTMGR: {"_type": "10100001", "24000001": order},
            bcd.BOOTMGR: {"_type": "10100002", "12000004": utf16("Windows Boot Manager\0")},
            "{11111111-0000-0000-0000-000000000001}": {"_type": "101fffff", "12000004": utf16("Fedora\0")}},
            "resume_pending": False, "hive_sequence": [5, 5]}
        listing = bcd.listing(store)
        self.assertEqual(listing["firmware_display_order"][1], "{11111111-0000-0000-0000-000000000001}")
        self.assertIsNone(listing["bootmgr_display_order"])
        self.assertEqual(listing["objects"]["{11111111-0000-0000-0000-000000000001}"],
                         {"type": "101fffff", "type_name": None, "description": "Fedora"})
        self.assertEqual(listing["objects"][bcd.BOOTMGR]["type_name"], "Windows boot manager")
        import experiment
        diff = experiment.Experiment.bcd_diff(listing, dict(listing, firmware_display_order=list(reversed(
            listing["firmware_display_order"]))))
        self.assertEqual((diff["bcd_objects"], "bcd_added" in diff), (3, False))
        self.assertEqual(diff["bcd_firmware_display_order_after"][0], "{11111111-0000-0000-0000-000000000001}")
        self.assertEqual(experiment.Experiment.bcd_diff(None, listing), {"bcd_compared": False})


class Priority(unittest.TestCase):
    """winvm: QEMU's nice value is read after QEMU has started, with the process's name."""

    def test_read_priority_from_proc(self):
        import winvm
        with tempfile.TemporaryDirectory() as proc:
            base = pathlib.Path(proc) / "77"
            base.mkdir()
            fields = ["S"] + ["0"] * 15 + ["10"] + ["0"] * 30     # field 19 (index 16 after the name) is nice
            (base / "stat").write_text("77 (qemu-system-x86) " + " ".join(fields) + "\n")
            (base / "comm").write_text("qemu-system-x86\n")
            self.assertEqual(winvm.read_priority(77, proc), {"nice": 10, "process_name": "qemu-system-x86"})
            self.assertEqual(winvm.read_priority(78, proc), {"nice": None, "process_name": None})

    def test_agent_stops_waiting_when_the_machine_has_gone(self):
        import winvm
        with tempfile.TemporaryDirectory() as tmp:
            agent = winvm.Agent("unused", pathlib.Path(tmp) / "serial.log")
            agent.sock = mock.Mock()
            started = time.time()
            with self.assertRaises(winvm.AgentError) as caught:
                agent.ps("shutdown /s /t 0", timeout=60, alive=lambda: False)
            agent.log.close()
        self.assertEqual(str(caught.exception), winvm.MACHINE_GONE)
        self.assertLess(time.time() - started, 5)

    def test_start_reads_after_qemu_started(self):
        import winvm
        calls = []

        class Popen:
            pid = 4242

            def __init__(self, *a, **kw):
                calls.append("popen")

            def poll(self):
                return None

        def priority(pid, proc="/proc"):
            calls.append("priority")
            # Before the pause the process is still `nice`; after it, QEMU.
            return ({"nice": 0, "process_name": "nice"} if "sleep" not in calls
                    else {"nice": 10, "process_name": "qemu-system-x86"})

        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            m = winvm.Machine("t", {"code": "c", "vars": "v", "disk": {"path": "d"}, "memory_mb": 1, "cpus": 1},
                              tmp / "out", tmp / "run")
            with mock.patch.object(winvm.subprocess, "Popen", Popen), \
                 mock.patch.object(winvm, "raise_oom_score", lambda pid: calls.append("oom") or {"read_back": 500}), \
                 mock.patch.object(winvm, "read_priority", priority), \
                 mock.patch.object(winvm.time, "sleep", lambda s: calls.append("sleep")), \
                 mock.patch.object(winvm, "Qmp", lambda *a, **kw: None), \
                 mock.patch.object(winvm.Agent, "connect", lambda self: None), \
                 mock.patch.object(winvm.shutil, "which", lambda name: "/usr/bin/nice"):
                with mock.patch("builtins.open", mock.mock_open()):
                    m.start()
            winvm.LIVE.clear()
        self.assertEqual(calls, ["popen", "oom", "priority", "sleep", "priority"])
        self.assertEqual((m.oom["nice"], m.oom["process_name"], m.oom["nice_ok"]), (10, "qemu-system-x86", True))
        self.assertEqual(m.oom["nice_at_popen"], {"nice": 0, "process_name": "nice"})
        self.assertEqual(m.oom["read_back"], 500)


class Preflight(unittest.TestCase):
    """ci/preflight.py with stand-ins: the QEMU starts use experiment.py's sizes and exactly one set each."""

    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp(prefix="preflight-test-"))
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def test_qemu_starts_and_heartbeat(self):
        import experiment
        import heartbeat
        import preflight
        blank = self.tmp / "blank.fd"
        blank.write_bytes(make_store())
        started = []

        class FakeMachine:
            def __init__(self, name, cfg, out, run, tpm):
                out.mkdir(parents=True, exist_ok=True)
                run.mkdir(parents=True, exist_ok=True)
                self.name, self.cfg, self.out, self.oom, self.tpm = name, dict(cfg), out, {"ok": True}, tpm
                self.agent = type("A", (), {"log": open(out / "serial.log", "ab")})()
                self.qmp = type("Q", (), {"command": lambda self, name, **a: {"status": "running"}})()
                self.hyperv_used = None
                # The real builder must accept every configuration.
                preflight.qemu.build(dict(self.cfg, qmp="q", serial="s", tpm_socket="t", name=name))

            def start(self):
                assert not self.cfg.get("hyperv_auto"), "the phases ask for one set, never the fallback"
                self.hyperv_used = self.cfg.get("hyperv", [])
                started.append(self)

            def screenshot(self, tag, keep=True):
                return self.out / "x.png", "BdsDxe: No bootable option or device was found"

            def key(self, name):
                pass

            def cpu_seconds(self):
                return 1.0

            def alive(self):
                return True

            def kill(self):
                pass

        def fake_run(argv, **kwargs):
            pathlib.Path(argv[-1]).write_bytes(b"QFI\xfb")
            return subprocess.CompletedProcess(argv, 0, "", "")

        work, out = self.tmp / "work", self.tmp / "out"
        work.mkdir()
        out.mkdir()
        with mock.patch.object(preflight.qemu, "firmware",
                               lambda: {"code": "/x/code.fd", "vars_blank": str(blank), "vars_enrolled": None}), \
             mock.patch.object(preflight, "Machine", FakeMachine), \
             mock.patch.object(preflight, "run_text", lambda *a: 'name "hv-balloon"\n'), \
             mock.patch.object(preflight.subprocess, "run", fake_run), \
             mock.patch.object(preflight.time, "sleep", lambda s: None):
            record = preflight.check_qemu(work, out, ["today", "hyperv-one-port", "today-one-port"])
            with mock.patch.object(preflight.stallcpu, "invariant_tsc", lambda machine: False):
                refused = preflight.check_qemu(work, out, ["today", "invtsc"])
        self.assertTrue(record["ok"], record)
        # The clock run's machines (report 5.32), before the download; one whose time counter QEMU drops fails the check.
        self.assertFalse(refused["ok"])
        self.assertIn("does not offer", refused["machines"]["pc-clock-invtsc"]["error"])
        started[:] = [m for m in started if "invtsc" not in m.name]
        clocks = {m.name.removeprefix("preflight-qemu-"): m.cfg for m in started if "pc-clock-" in m.name}
        self.assertEqual({n: (c["hyperv"], c["second_channel"]) for n, c in clocks.items()}, {
            "pc-clock-hyperv-one-port": (["hv-vpindex", "hv-synic", "hv-time", "hv-stimer"], False), "pc-clock-today-one-port": ([], False)})
        by = {m.name.replace("preflight-qemu-", ""): m.cfg for m in started}
        # TUR's entry (phase native0b) in a blank copy of the template, read back, and the stand-in PC started
        # once with that store, as a native start (no CD drives, its own TPM).
        tur = record["tur_entry"]
        self.assertTrue(tur["written"], tur)
        self.assertEqual((tur["number"], tur["boot_order_after"][0]), ("00D0", "00D0"))
        self.assertEqual((tur["after_the_firmware_ran"]["exists"], tur["after_the_firmware_ran"]["position"]), (True, 0))
        native = by["pc-tur-entry"]
        self.assertNotIn("cdroms", native)
        self.assertNotIn("bootindex", native["disk"])
        self.assertEqual((native["cpus"], native["memory_mb"], native["identity"]),
                         (experiment.PC_CPUS, experiment.PC_MEMORY_MB, experiment.PC_IDENTITY))
        self.assertTrue(next(m for m in started if m.name.endswith("pc-tur-entry")).tpm.name == "tpm-pc")
        # Arm A's BootNext (report 5.19): written and read back; the guest's machine, with -no-reboot, started once
        # with it; what the firmware did is recorded (the stand-in firmware does nothing).
        nxt = record["boot_next"]
        self.assertTrue(nxt["written"], nxt)
        self.assertEqual((nxt["entry"], nxt["boot_next"], nxt["in_boot_order"]), ("00D0", "00D0", False))
        self.assertEqual(nxt["after_the_firmware_ran"]["boot_next_gone"], False)
        self.assertEqual(nxt["after_the_firmware_ran"]["boot_entries"]["boot_next"], "00D0")
        self.assertTrue(by["guest-boot-next"]["no_reboot"])
        self.assertTrue(all(cfg.get("no_reboot") for name, cfg in by.items() if name.startswith("guest-")))
        self.assertFalse(any(cfg.get("no_reboot") for name, cfg in by.items() if not name.startswith("guest-")))
        # A template the writer cannot change fails the check (before the download, not after the installation).
        blank.write_bytes(b"\0" * 4096)
        with mock.patch.object(preflight.qemu, "firmware",
                               lambda: {"code": "/x/code.fd", "vars_blank": str(blank), "vars_enrolled": None}), \
             mock.patch.object(preflight, "Machine", FakeMachine), \
             mock.patch.object(preflight, "run_text", lambda *a: 'name "hv-balloon"\n'), \
             mock.patch.object(preflight.subprocess, "run", fake_run), \
             mock.patch.object(preflight.time, "sleep", lambda s: None):
            failed = preflight.check_qemu(work, out)
        self.assertFalse(failed["ok"])
        self.assertIn("TUR's firmware entry: not written", failed["error"])
        blank.write_bytes(make_store())
        self.assertEqual((by["install"]["cpus"], by["install"]["memory_mb"]), (experiment.PC_CPUS, experiment.PC_MEMORY_MB))
        for name in ("guest-plain", "guest-hv-full-layer", "guest-ahci-layer"):
            self.assertEqual((by[name]["cpus"], by[name]["memory_mb"]),
                             (experiment.GUEST_CPUS, experiment.GUEST_MEMORY_MB))
        self.assertEqual((by["guest-plain"]["hyperv"], by["guest-plain"]["balloon"]), ([], False))
        self.assertEqual((by["guest-hv-full-layer"]["hyperv"], by["guest-hv-full-layer"]["balloon"]),
                         (experiment.qemu.HYPERV_SETS[0], True))
        self.assertEqual(by["guest-ahci-layer"]["disk"]["controller"], "ahci")
        trip5 = by["guest-trip-5"]                       # carried identity, no TPM, the full set, direct
        self.assertEqual((trip5["identity"], trip5["hyperv"], trip5["disk"]["format"], trip5["disk"]["serial"]),
                         (experiment.PC_IDENTITY, experiment.qemu.HYPERV_SETS[0], "raw", experiment.PC_DISK_SERIAL))
        self.assertIsNone(next(m for m in started if m.name.endswith("guest-trip-5")).tpm)
        memory = preflight.check_memory()
        self.assertEqual(memory["needed_gib"], round((experiment.PC_MEMORY_MB + experiment.HOST_RESERVE_MB) / 1024, 1))

        class Created:
            def open(self, request, timeout=None):
                class R(io.BytesIO):
                    def __enter__(s):
                        return s

                    def __exit__(s, *e):
                        return False
                return R(json.dumps({"id": 99}).encode())

        env = {"GITHUB_TOKEN": TOKEN, "GITHUB_REPOSITORY": "o/r", "GITHUB_SHA": "abc"}
        with mock.patch.object(heartbeat, "OPENER", Created()), \
             mock.patch.object(heartbeat, "RUN", lambda argv, **kw: subprocess.CompletedProcess(argv, 1, "", "")):
            beat = preflight.check_heartbeat(work, out, env)
        self.assertEqual((beat["ok"], beat["api"], beat["check_run_id"], beat["monitor_file"]), (True, "accepted", 99, True))
        self.assertEqual(experiment.load_state(work / "vm")["check_run_id"], 99)
        with mock.patch.object(heartbeat, "RUN", lambda argv, **kw: subprocess.CompletedProcess(argv, 1, "", "")):
            beat = preflight.check_heartbeat(self.tmp / "work2", out, {})     # no token: reported, never a failure
        self.assertTrue(beat["ok"])
        self.assertIn("print only", beat["api"])

    def test_a_guest_reset_is_a_finding_any_other_end_a_failure(self):
        # Report 5.20: under -no-reboot a firmware reset of a guest machine on a fresh store ends QEMU with SHUTDOWN
        # reason guest-reset: recorded for that machine, never a failure. A machine that dies otherwise still fails.
        import preflight
        blank = self.tmp / "blank.fd"
        blank.write_bytes(blank_store())

        def machine_class(resets: set, dies: set):
            class FakeMachine:
                def __init__(self, name, cfg, out, run, tpm):
                    out.mkdir(parents=True, exist_ok=True)
                    self.short = name.replace("preflight-qemu-", "")
                    self.cfg, self.oom, self.hyperv_used = dict(cfg), {"ok": True}, cfg.get("hyperv", [])
                    self.agent = type("A", (), {"log": open(out / "serial.log", "ab")})()
                    self.qmp = type("Q", (), {"command": lambda s, n, **a: {"status": "running"}})()
                    self.early_exit = {"after_s": 1.2, "reason": "guest-reset"} if self.short in resets else None

                def start(self):
                    pass

                def alive(self):
                    return self.short not in resets | dies

                def exit_event(self):
                    return {"guest": True, "reason": "guest-reset"} if self.short in resets else None

                def screenshot(self, tag, keep=True):
                    return self.cfg and pathlib.Path("x.png"), "BdsDxe: No bootable option or device was found"

                def key(self, name):
                    pass

                def cpu_seconds(self):
                    return 1.0

                def kill(self):
                    pass
            return FakeMachine

        def check(resets, dies):
            with mock.patch.object(preflight.qemu, "firmware",
                                   lambda: {"code": "/x/code.fd", "vars_blank": str(blank), "vars_enrolled": None}), \
                 mock.patch.object(preflight, "Machine", machine_class(resets, dies)), \
                 mock.patch.object(preflight, "run_text", lambda *a: 'name "hv-balloon"\n'), \
                 mock.patch.object(preflight.subprocess, "run",
                                   lambda argv, **kw: subprocess.CompletedProcess(argv, 0, "", "")), \
                 mock.patch.object(preflight.time, "sleep", lambda s: None):
                return preflight.check_qemu(self.tmp / "work", self.tmp / "out")

        (self.tmp / "work").mkdir()
        (self.tmp / "out").mkdir()
        record = check({"guest-plain", "guest-trip-5", "guest-boot-next"}, set())
        self.assertTrue(record["ok"], record)
        for tag in ("guest-plain", "guest-trip-5", "guest-boot-next"):
            entry = record["machines"][tag]
            self.assertIn("guest-reset", entry["finding"], tag)
            self.assertEqual(entry["qemu_exit_event"]["reason"], "guest-reset")
            self.assertIn("empty 1 GiB disk", entry["differs_from_trip_1"])
        self.assertIn("tpm: True", record["machines"]["guest-plain"]["finding"])
        self.assertIn("tpm: False", record["machines"]["guest-trip-5"]["finding"])
        self.assertIsNone(record["fresh_store_resets"]["guest-hv-full-layer"])
        self.assertIn("trip-1's guest start is the first place", record["fresh_store_resets_can_show"])
        self.assertFalse(check(set(), {"guest-plain"})["ok"])          # died without guest-reset: a failure
        self.assertFalse(check({"install"}, set())["ok"])              # the stand-in PC has no -no-reboot


class Workflow(unittest.TestCase):
    """The workflow agrees with experiment.py, and its uploads are behind the guard."""

    @classmethod
    def setUpClass(cls):
        text = WORKFLOW.read_text()
        cls.text = text
        job = text[text.index("\n  experiment:\n"):]
        cls.job = job
        cls.steps = re.split(r"\n      - ", job)[1:]

    def step_with(self, needle: str) -> str:
        found = [s for s in self.steps if needle in s]
        self.assertEqual(len(found), 1, needle)
        return found[0]

    def options(self, name: str) -> tuple[list[str], str]:
        block = re.search(rf"\n      {name}:\n(.*?)(?=\n      [a-z_]+:\n|\npermissions:)", self.text, re.S).group(1)
        options = re.search(r"options: \[([^\]]*)\]", block)
        default = re.search(r'default: "([^"]*)"', block).group(1)
        return ([o.strip().strip('"') for o in options.group(1).split(",")] if options else []), default

    def test_phase_order_and_limits(self):
        import experiment
        order = re.findall(r"experiment\.py\" --phase ([a-z0-9-]+)", self.job)
        self.assertEqual(order, experiment.PHASES)
        for name in experiment.PHASES[1:]:
            step = self.step_with(f"--phase {name} ")
            limit = int(re.search(r"timeout-minutes: (\d+)", step).group(1))
            self.assertEqual(limit, experiment.PHASE_MINUTES[name], name)
            self.assertEqual(re.search(r"id: (\S+)", step).group(1), name.replace("-", "_"))
        self.assertEqual(sorted(experiment.PHASE_MINUTES), sorted(experiment.PHASES[1:]))
        install = self.step_with("--phase install ")
        table = json.loads(re.search(r"fromJSON\('(\{[^']*\})'\)\[inputs\.install_minutes\]", install).group(1))
        options, default = self.options("install_minutes")
        self.assertEqual(sorted(table), sorted(options))
        for minutes, limit in table.items():
            self.assertEqual(limit, int(minutes) + experiment.INSTALL_EXTRA_MINUTES)
        self.assertEqual(int(default), experiment.INSTALL_DEFAULT_MINUTES)
        fallback = int(re.search(r"\[inputs\.install_minutes\] \|\| (\d+)", install).group(1))
        self.assertEqual(fallback, table[default])

    def test_budget_adds_up(self):
        """The default selection's step limits fit the default budget; all fourteen fit an offered budget."""
        import experiment
        budgets, default = self.options("budget_minutes")
        install = experiment.INSTALL_DEFAULT_MINUTES + experiment.INSTALL_EXTRA_MINUTES
        default_sum = install + sum(experiment.PHASE_MINUTES[n] for n in experiment.DEFAULT_PHASES[1:])
        all_sum = install + sum(experiment.PHASE_MINUTES.values())
        self.assertEqual(default, "240")
        self.assertLessEqual(default_sum, int(default))
        self.assertEqual(default_sum, 223)                    # 65 + 10 + 18 + 15 (native0c) + 5 x 15 + 30 + 10
        separating = install + sum(experiment.PHASE_MINUTES[n] for n in experiment.SEPARATING_PHASES[1:])
        self.assertEqual(separating, 190)                     # 65 + 10 + 18 + 30 + 15 + 30 + 12 + 10
        self.assertLessEqual(separating, int(default))
        asked = install + sum(experiment.PHASE_MINUTES[n] for n in experiment.MATRIX_PHASES[1:])
        self.assertEqual(asked, 205)                          # 65 + 10 + 120 + 10
        self.assertLessEqual(asked, int(default))
        # The matrix ends itself inside its step, with the margin every phase keeps; a stalled attempt fits what is left.
        self.assertLess(experiment.MATRIX_TOTAL_MINUTES,
                        experiment.PHASE_MINUTES["resume-matrix"] - experiment.PHASE_MARGIN_MINUTES)
        self.assertLess(experiment.MATRIX_ATTEMPT_LEAST_MINUTES, min(experiment.MATRIX_ATTEMPT_MOST_MINUTES.values()))
        # All nineteen are never selected together (states twice over): 458, past every budget offered.
        self.assertEqual(all_sum, 458)
        description = re.search(r"budget_minutes:\n\s+description: \"([^\"]*)\"", self.text).group(1)
        for figure in ("223", "190", "205", "458"):
            self.assertIn(figure, description)
        # Final's limit is kept back from the phases before it, and each phase ends itself before its limit.
        self.assertGreater(experiment.PHASE_MINUTES["final"], experiment.PHASE_MARGIN_MINUTES)
        self.assertTrue(experiment.final_follows("states", ",".join(experiment.DEFAULT_PHASES)))
        self.assertFalse(experiment.final_follows("controller", ",".join(experiment.PHASES)))
        self.assertFalse(experiment.final_follows("final"))

    def test_matrix_inputs(self):
        import experiment
        self.assertEqual(self.options("matrix_attempts"), ([str(n) for n in experiment.MATRIX_ATTEMPTS], "16"))
        self.assertEqual(self.options("matrix_first"), (["tur", "windows"], "tur"))
        self.assertEqual(self.options("matrix_history"), (["fast-startup", "cold"], "fast-startup"))
        step = self.step_with("--phase resume-matrix ")
        self.assertIn('--matrix-history "$MATRIX_HISTORY"', step)
        self.assertIn("MATRIX_HISTORY: ${{ inputs.matrix_history }}", step)
        self.assertIn('--matrix-attempts "$MATRIX_ATTEMPTS" --matrix-first "$MATRIX_FIRST"', step)
        self.assertIn("MATRIX_ATTEMPTS: ${{ inputs.matrix_attempts }}", step)
        self.assertIn("MATRIX_FIRST: ${{ inputs.matrix_first }}", step)

    def test_clock_input(self):
        import clock
        import experiment
        self.assertEqual(self.options("clock_conditions"), ([], ""))
        for name in clock.CONDITIONS:
            self.assertEqual(clock.parse(f"today,{name}" if name != "today" else ""), ["today", name] if name != "today" else [])
        for needle in ("--phase resume-matrix ", "preflight.py\" "):
            step = self.step_with(needle)
            self.assertIn('--clock-conditions "$CLOCK_CONDITIONS"', step)
            self.assertIn("CLOCK_CONDITIONS: ${{ inputs.clock_conditions }}", step)
        self.assertLess(experiment.CLOCK_TOTAL_MINUTES, experiment.PHASE_MINUTES["resume-matrix"] - experiment.PHASE_MARGIN_MINUTES)
        self.assertGreater(experiment.CLOCK_ATTEMPT_MOST_MINUTES, experiment.CLOCK_ATTEMPT_LEAST_MINUTES)
        self.assertGreater(experiment.CLOCK_RETURN_WAIT_S, experiment.watchdog.STALL_WINDOW_S + 9)
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            experiment.main(["--phase", "resume-matrix", "--work", "w", "--iso", "i", "--out", "o", "--clock-conditions", "hyperv"])

    def test_every_step_has_a_limit_and_nothing_waits_or_retriggers(self):
        for step in self.steps:
            self.assertRegex(step, r"timeout-minutes: ", step[:80])
        self.assertNotRegex(self.text, r"(?m)^\s*wait\b")
        self.assertNotRegex(self.text, r"gh workflow|/dispatches|workflow_call|repository_dispatch|(?m:^  (push|schedule|pull_request):)")
        self.assertIn("defaults:\n  run:\n    shell: bash\n", self.text)       # GitHub then runs bash -eo pipefail

    def test_job_limit_tables(self):
        import experiment
        tables = re.findall(r"fromJSON\('(\{[^']*\})'\)\[inputs\.budget_minutes\]", self.job)
        self.assertEqual(len(tables), 2)                           # the job's limit and JOB_MINUTES
        self.assertEqual(tables[0], tables[1])
        budgets, default = self.options("budget_minutes")
        self.assertEqual(sorted(json.loads(tables[0]), key=int), sorted(budgets, key=int))
        for budget, limit in json.loads(tables[0]).items():
            self.assertEqual(limit, int(budget) + 30)
            self.assertGreater(limit - int(budget), experiment.JOB_RESERVE_MINUTES)
        self.assertIn(f"|| {json.loads(tables[0])[default]} }}}}", self.job.split("steps:", 1)[0])

    def test_every_upload_is_behind_a_chown_and_the_guard(self):
        uploads = [i for i, s in enumerate(self.steps) if "upload-artifact@" in s]
        names = [re.search(r"name: (\S+)", self.steps[i].split("with:", 1)[1]).group(1) for i in uploads]
        self.assertEqual(len(names), len(set(names)))
        self.assertEqual(names[0], "exp-dualrun-0-checks")
        self.assertEqual(names[-1], "exp-dualrun-experiment")
        import experiment
        self.assertEqual(names[1:-1], [f"exp-dualrun-{n}-{name}" for n, name in enumerate(experiment.PHASES, start=1)])
        for i in uploads:
            upload, guard = self.steps[i], self.steps[i - 1]
            self.assertRegex(upload, r"if: \$\{\{ always\(\)")
            self.assertIn("artifact-guard.py", guard)
            # The output folder is the runner's again before the guard reads (and may delete) every file in it.
            self.assertLess(guard.index('sudo chown -R "$(id -u):$(id -g)" "$WORK/out"'), guard.index("artifact-guard.py"))
            guard_id = re.search(r"id: (\S+)", guard).group(1)
            self.assertIn(f"steps.{guard_id}.outcome == 'success'", upload)
            self.assertNotIn("artifact-guard.py\" \"$WORK/out\" || true", guard)    # a failed guard stops the upload
            self.assertIn("path: ${{ env.WORK }}/out/", upload)
        # After every phase step comes its guard, then its upload.
        for number, name in enumerate(experiment.PHASES, start=1):
            index = self.steps.index(self.step_with(f"--phase {name} "))
            self.assertIn(f"id: guard{number}", self.steps[index + 1])
            self.assertIn(f"steps.{name.replace('-', '_')}.outcome != 'skipped'", self.steps[index + 1])
            self.assertIn(f"name: exp-dualrun-{number}-{name}", self.steps[index + 2])
        self.assertNotIn("download-artifact", self.text)

    def test_the_last_step_checks_every_selected_phase(self):
        last = self.steps[-1]
        self.assertIn("name: Every selected phase did its work", last)
        self.assertIn("name: exp-dualrun-experiment", self.steps[-2])            # after the last upload
        self.assertIn("if: ${{ !cancelled() }}", last)
        self.assertRegex(last, r"timeout-minutes: \d+")
        self.assertIn('python3 -I "$DR_CI/outcome.py"', last)
        self.assertNotIn("|| true", last)
        # What it reads is still there: the clean-up step removes these three folders of $WORK, never out.
        removed = re.search(r"sudo rm -rf (.*?) \|\|", self.step_with("name: Remove the medium and the disks")).group(1)
        self.assertEqual(removed.split(), ['"$WORK/media"', '"$WORK/vm"', '"$WORK/store"'])

    def test_phase_conditions(self):
        import experiment
        for name in experiment.PHASES:
            step = self.step_with(f"--phase {name} ")
            condition = re.search(r"if: \$\{\{ (.*) \}\}", step).group(1)
            self.assertTrue(condition.startswith("!cancelled() && steps.medium.outcome == 'success'"), name)
            self.assertIn(f"steps.inputs.outputs.{name.replace('-', '_')} == 'yes'", condition)
            if name != "install":
                self.assertIn("steps.install.outputs.installed == 'yes'", condition)
        for step in self.steps:
            if "Remove the medium and the disks" in step or step.startswith("name: Results"):
                self.assertIn("if: always()", step)

    def test_token_only_where_needed(self):
        import experiment
        holders = [s for s in self.steps if "github.token" in s]
        self.assertEqual(len(holders), 1 + len(experiment.PHASES))
        self.assertTrue(all("--phase " in s or "preflight.py" in s for s in holders))
        self.assertIn("checks: write", self.job.split("steps:", 1)[0])
        self.assertNotIn("GITHUB_TOKEN", self.text.split("\n  experiment:\n")[0].split("\njobs:\n", 1)[1])

    def test_inputs_step_matches_phases(self):
        import experiment
        step = self.step_with("id: inputs")
        self.assertEqual(re.search(r'all="([^"]+)"', step).group(1).split(), experiment.PHASES)
        self.assertEqual(re.search(r'default="([^"]+)"', step).group(1).split(), experiment.DEFAULT_PHASES)
        self.assertIn('read -ra asked <<< "$default"', step)
        description = re.search(r"phases:\n\s+description: \"([^\"]*)\"", self.text).group(1)
        self.assertIn(",".join(experiment.PHASES), description)
        self.assertIn("Empty: the default selection, " + ",".join(experiment.DEFAULT_PHASES), description)
        self.assertIn("The separating run of report 5.23: " + ",".join(experiment.SEPARATING_PHASES), description)
        self.assertIn("The resume matrix of report 5.27: " + ",".join(experiment.MATRIX_PHASES), description)
        for excluded in ("resume-matrix", "guest-hv-basic", "guest-hv-full", "controller"):
            self.assertNotIn(excluded, experiment.DEFAULT_PHASES)
        self.assertNotIn("remoteapp", experiment.PHASES)



class BlankTemplate(unittest.TestCase):
    """The firmware's blank variable template has no BootOrder at all (run 48646976259: the preflight's
    check refused TUR's entry there, 'added [BootOrder]', and the run stopped before the download)."""

    def test_entry_into_a_store_without_any_boot_order(self):
        import experiment
        from dualrunlib import ovmfvars
        size = 64 * 1024
        data = bytearray(b"\xff" * size)
        data[0:16] = ovmfvars.AUTH_STORE.bytes_le
        data[16:20] = size.to_bytes(4, "little")
        data[20], data[21] = 0x5A, 0xFE
        data[22:28] = b"\0" * 6
        self.assertNotIn("BootOrder", ovmfvars.current(bytes(data)))
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder) / "vars.fd"
            path.write_bytes(bytes(data))
            record = experiment.write_tur_entry(path, ESP)
            self.assertTrue(record["written"], record)
            self.assertEqual(record["boot_order_after"], [record["number"]])
            # Any other new variable is still refused.
            now = bytearray(path.read_bytes())
            before = ovmfvars.current(bytes(data))
            ovmfvars.set_variable(now, "Boot0007", ovmfvars.load_option("x", 1, ESP["part_guid"], 1, 1, "\\x"))
            expected = ovmfvars.load_option(experiment.TUR_ENTRY_DESCRIPTION, ESP["index"], ESP["part_guid"],
                                            ESP["first_lba"], ESP["sectors"])
            problems = experiment.verify_tur_entry(bytes(now), before, record["number"], expected)
            self.assertTrue(any("Boot0007" in p for p in problems), problems)

    def test_boot_next_probe_in_a_store_without_any_boot_order(self):
        # Report 5.19's preflight check, on the real shape of the blank template (no BootOrder at all).
        import preflight
        from dualrunlib import ovmfvars
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder) / "vars.fd"
            path.write_bytes(blank_store())
            record = preflight.write_boot_next_probe(path, ESP)
            self.assertTrue(record["written"], record)
            self.assertEqual(record["boot_order_before"], "absent")
            now = ovmfvars.current(path.read_bytes())
            self.assertEqual(sorted(now), ["Boot00D0", "BootNext"])
            self.assertEqual(ovmfvars.boot_next(path.read_bytes()), 0x00D0)
            full = pathlib.Path(folder) / "full.fd"
            full.write_bytes(filled(blank_store()))
            self.assertFalse(preflight.write_boot_next_probe(full, ESP)["written"])


def blank_store(size: int = 64 * 1024) -> bytes:
    """The firmware's blank template as it really is: a store with NO variables, not even a BootOrder (run
    48646976259's preflight failed on exactly this)."""
    from dualrunlib import ovmfvars
    data = bytearray(b"\xff" * size)
    data[0:16] = ovmfvars.AUTH_STORE.bytes_le
    data[16:20] = size.to_bytes(4, "little")
    data[20], data[21] = 0x5A, 0xFE
    data[22:28] = b"\0" * 6
    return bytes(data)


def filled(data: bytes) -> bytes:
    from dualrunlib import ovmfvars
    data = bytearray(data)
    try:
        for n in range(10000):
            ovmfvars.set_variable(data, f"FILL{n}", b"\0" * 256)
    except ovmfvars.VarsError:
        pass
    return bytes(data)


# Windows' optional data as efibootmgr shows it on ordinary PCs ("WINDOWS" then BCDOBJECT={9dea862c-...}).
# NOT read from any run (5.18 kept only a hash of the value): a stand-in, to check that the rule neither needs
# nor stumbles over it. What a real entry may have that these stand-ins lack: other optional bytes, another
# letter case in the path (tested below), or extra device-path nodes (refused: see test_rule_is_strict).
WINDOWS_OPTIONAL = (b"WINDOWS\0" + bytes([1, 0, 0, 0, 0x88, 0, 0, 0, 0x78, 0, 0, 0])
                    + "BCDOBJECT={9dea862c-5cdd-4e70-acc1-f32b344d4795}\0".encode("utf-16-le"))


def pc_store_of_5_18() -> bytes:
    """The stand-in PC's store as run 48649937193 left it after native-2 (5.18): two identical "Windows Boot
    Manager" entries, 0003 and 0001, TUR's 00D0 third, the disk 0002, UiApp 0000. One entry with attributes
    other than NV|BS|RT (0x3), so that the copy of attributes is seen."""
    from dualrunlib import ovmfvars
    data = bytearray(blank_store())
    option = ovmfvars.load_option
    wbm = option("Windows Boot Manager", ESP["index"], ESP["part_guid"], ESP["first_lba"], ESP["sectors"]) \
        + WINDOWS_OPTIONAL
    ovmfvars.set_variable(data, "Boot0000", option("UiApp", 1, ESP["part_guid"], 1, 1, "\\ui"))
    ovmfvars.set_variable(data, "Boot0002", option("UEFI QEMU NVMe Ctrl PCNVME0001 1", 1, ESP["part_guid"], 1, 1,
                                                   "\\x"), attributes=0x3)
    ovmfvars.set_variable(data, "Boot0003", wbm)
    ovmfvars.set_variable(data, "Boot0001", wbm)
    ovmfvars.set_variable(data, "Boot00D0", option("Fedora", ESP["index"], ESP["part_guid"], ESP["first_lba"],
                                                   ESP["sectors"]))
    ovmfvars.set_variable(data, "BootOrder", bytes([3, 0, 1, 0, 0xD0, 0, 2, 0, 0, 0]))
    ovmfvars.set_variable(data, "Timeout", b"\0\0")               # not a boot variable: never copied
    return bytes(data)


class MirrorStore(unittest.TestCase):
    """dualrunlib/ovmfvars: the guest's store of arm A (report 5.19) on real-format stores."""

    def setUp(self):
        from dualrunlib import ovmfvars
        self.ov = ovmfvars

    def test_mirror_equals_the_source_with_attributes(self):
        source = self.ov.boot_variables(pc_store_of_5_18())
        self.assertEqual(sorted(source), ["Boot0000", "Boot0001", "Boot0002", "Boot0003", "Boot00D0", "BootOrder"])
        self.assertEqual(source["Boot0002"][0], 0x3)
        template = bytearray(blank_store())
        self.ov.set_variable(template, "Boot0009", self.ov.load_option("stale", 1, ESP["part_guid"], 1, 1, "\\s"))
        data, record = self.ov.mirror(bytes(template), source)
        self.assertEqual(self.ov.boot_variables(bytes(data)), source)        # names, values AND attributes
        self.assertEqual(record["template_entries_removed"], ["Boot0009"])
        self.assertNotIn("Timeout", self.ov.current(bytes(data)))
        # The blank template has no BootOrder (run 48646976259): the mirror's comes from the source.
        data, _ = self.ov.mirror(blank_store(), source)
        self.assertEqual(self.ov.boot_entries(bytes(data))["boot_order"], ["0003", "0001", "00D0", "0002", "0000"])
        with self.assertRaises(self.ov.VarsError):
            self.ov.mirror(blank_store(), dict(source, Boot0004=(0x27, b"x" * 8)))     # authenticated: refused

    def test_boot_next_set_and_read_back(self):
        data, record = self.ov.guest_mirror(blank_store(), self.ov.boot_variables(pc_store_of_5_18()),
                                            exclude=["00D0"], esp_guid=ESP["part_guid"])
        self.assertEqual(self.ov.boot_next(bytes(data)), 0x0003)
        self.assertEqual(self.ov.current(bytes(data))["BootNext"], bytes([3, 0]))
        self.assertEqual(self.ov.boot_entries(bytes(data))["boot_next"], "0003")
        self.assertEqual(record["boot_next"], "0003")
        with self.assertRaises(self.ov.VarsError):
            self.ov.set_boot_next(bytearray(data), 0x0042)                   # no Boot0042
        with self.assertRaises(self.ov.VarsError):
            self.ov.set_boot_next(bytearray(data), 0x10000)

    def test_the_duplicate_case_of_5_18_picks_the_first_in_boot_order(self):
        store = pc_store_of_5_18()
        chosen = self.ov.windows_entry(store, exclude=["00D0"])
        self.assertEqual((chosen["number"], chosen["position"]), ("0003", 0))
        self.assertIn("WINDOWS", chosen["optional"])
        self.assertIn("BCDOBJECT={9dea862c-5cdd-4e70-acc1-f32b344d4795}", chosen["optional"])
        data = bytearray(store)
        self.ov.set_variable(data, "BootOrder", bytes([0xD0, 0, 1, 0, 3, 0, 2, 0, 0, 0]))   # TUR's first, then 0001
        self.assertEqual(self.ov.windows_entry(bytes(data), exclude=["00D0"])["number"], "0001")
        # Without the exclusion TUR's stand-in entry (it points at bootmgfw.efi too) would be taken: hence it.
        self.assertEqual(self.ov.windows_entry(bytes(data))["number"], "00D0")

    def test_the_rule_is_strict(self):
        data = bytearray(blank_store())
        option = self.ov.load_option
        self.ov.set_variable(data, "Boot0001", option("Windows Boot Manager", 1, ESP["part_guid"], 1, 1,
                                                      "\\EFI\\MICROSOFT\\BOOT\\BOOTMGFW.EFI"))
        self.ov.set_variable(data, "Boot0002", option("Windows Boot Manager", 1, ESP["part_guid"], 1, 1,
                                                      "\\EFI\\Boot\\bootx64.efi"))
        self.ov.set_variable(data, "BootOrder", bytes([2, 0, 1, 0]))
        self.assertEqual(self.ov.windows_entry(bytes(data))["number"], "0001")      # letter case ignored
        with self.assertRaises(self.ov.VarsError):                                   # another partition
            self.ov.windows_entry(bytes(data), esp_guid="00000000-0000-4000-8000-000000000001")

    def test_no_windows_entry_is_refused(self):
        data = bytearray(blank_store())
        self.ov.set_variable(data, "Boot0000", self.ov.load_option("UiApp", 1, ESP["part_guid"], 1, 1, "\\ui"))
        self.ov.set_variable(data, "Boot0005", self.ov.load_option("Windows Boot Manager", 1, ESP["part_guid"], 1, 1))
        self.ov.set_variable(data, "BootOrder", bytes([0, 0]))
        with self.assertRaises(self.ov.VarsError) as caught:
            self.ov.windows_entry(bytes(data))
        self.assertIn("no Windows entry in BootOrder", str(caught.exception))
        self.assertIn("entries outside BootOrder: 0005", str(caught.exception))
        with self.assertRaises(self.ov.VarsError) as caught:
            self.ov.guest_mirror(blank_store(), self.ov.boot_variables(bytes(data)))
        # A PC store with no BootOrder at all (a blank one): refused too, and says so.
        with self.assertRaises(self.ov.VarsError) as caught:
            self.ov.windows_entry(blank_store())
        self.assertIn("BootOrder is empty or absent", str(caught.exception))

    def test_a_full_store_is_refused(self):
        with self.assertRaises(self.ov.VarsError) as caught:
            self.ov.guest_mirror(filled(blank_store()), self.ov.boot_variables(pc_store_of_5_18()), exclude=["00D0"])
        self.assertIn("full", str(caught.exception))

    def test_diff_after_a_session(self):
        mirror, _ = self.ov.guest_mirror(blank_store(), self.ov.boot_variables(pc_store_of_5_18()), exclude=["00D0"])
        after = bytearray(mirror)
        for v in self.ov.variables(bytes(after)):
            if v["valid"] and v["name"] == "BootNext":
                after[v["offset"] + 2] &= self.ov.VAR_DELETED            # as the firmware spends it
        self.ov.set_variable(after, "Boot0004", self.ov.load_option("Windows Boot Manager", ESP["index"],
                                                                    ESP["part_guid"], ESP["first_lba"], ESP["sectors"]))
        found = self.ov.diff(bytes(mirror), bytes(after))
        self.assertEqual((found["added"], found["removed"], found["changed"], found["boot_next_gone"]),
                         (["Boot0004"], ["BootNext"], [], True))
        self.assertEqual((found["boot_next_before"], found["boot_next_after"]), ("0003", None))
        self.assertIn("0004", found["boot_after"]["entries"])
        same = self.ov.diff(bytes(mirror), bytes(mirror))
        self.assertEqual((same["added"], same["boot_next_gone"], "boot_after" in same), ([], False, False))

    def test_efivarfs_files(self):
        # Four bytes of attributes (little-endian), then the value: synthetic files, as Linux's efivarfs shows them.
        self.assertEqual(self.ov.parse_efivarfs(bytes([7, 0, 0, 0]) + b"abc"), (7, b"abc"))
        with self.assertRaises(self.ov.VarsError):
            self.ov.parse_efivarfs(b"\x07\x00")
        source = self.ov.boot_variables(pc_store_of_5_18())
        with tempfile.TemporaryDirectory() as folder:
            for name, (attributes, value) in source.items():
                pathlib.Path(folder, f"{name}-{self.ov.GLOBAL}").write_bytes(attributes.to_bytes(4, "little") + value)
            pathlib.Path(folder, f"BootCurrent-{self.ov.GLOBAL}").write_bytes(bytes([6, 0, 0, 0, 3, 0]))
            pathlib.Path(folder, f"Boot0007-11111111-2222-3333-4444-555555555555").write_bytes(bytes([7, 0, 0, 0, 1]))
            read = self.ov.efivarfs_boot_variables(folder)
        self.assertEqual(read, source)
        self.assertEqual(self.ov.mirror(blank_store(), read)[0], self.ov.mirror(blank_store(), source)[0])


class LauncherVars(unittest.TestCase):
    """tur-dualrun vars --mirror-from: the launcher's own command, as the harness calls it (no root)."""

    def run_vars(self, *argv):
        done = subprocess.run([sys.executable, "-B", str(CI.parent / "tur-dualrun"), "vars", *argv],
                              capture_output=True, text=True, timeout=60)
        try:
            return done.returncode, json.loads(done.stdout), done.stderr
        except ValueError:
            return done.returncode, {}, done.stderr

    def test_mirror_mode(self):
        from dualrunlib import ovmfvars
        with tempfile.TemporaryDirectory() as folder:
            folder = pathlib.Path(folder)
            pc, template, out = folder / "pc.fd", folder / "blank.fd", folder / "guest.fd"
            pc.write_bytes(pc_store_of_5_18())
            template.write_bytes(blank_store())
            session = folder / "session.json"
            session.write_text(json.dumps({"esp": dict(ESP)}))
            before = pc.read_bytes()
            code, value, err = self.run_vars("--mirror-from", str(pc), "--template", str(template), "--exclude", "00D0",
                                             "--session", str(session), "--out", str(out))
            self.assertEqual(code, 0, err)
            self.assertEqual(pc.read_bytes(), before)                        # the PC's store is only read
            self.assertEqual((value["boot_next"], value["windows_entry"]["number"], value["excluded"]),
                             ("0003", "0003", ["00D0"]))
            self.assertEqual(value["sha256"], __import__("hashlib").sha256(out.read_bytes()).hexdigest()[:16])
            self.assertEqual(ovmfvars.boot_next(out.read_bytes()), 3)
            code, value, _ = self.run_vars("--mirror-from", str(pc), "--template", str(template), "--boot-next", "0001",
                                           "--out", str(out))
            self.assertEqual((code, value["boot_next"]), (0, "0001"))
            code, _, err = self.run_vars("--mirror-from", str(pc), "--template", str(template), "--out", str(pc))
            self.assertEqual(code, 1)
            self.assertIn("never the PC's store", err)
            self.assertEqual(pc.read_bytes(), before)
            empty = folder / "empty.fd"
            empty.write_bytes(blank_store())
            code, value, err = self.run_vars("--mirror-from", str(empty), "--template", str(template), "--out",
                                             str(folder / "x.fd"))
            self.assertEqual(code, 1)
            self.assertIn("no Windows entry", value["error"])
            self.assertFalse((folder / "x.fd").exists())


if __name__ == "__main__":
    if len(sys.argv) >= 4 and sys.argv[1] == "--drive":
        sys.exit(drive(sys.argv[2], sys.argv[3]))
    unittest.main(verbosity=2)
