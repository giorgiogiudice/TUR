#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Cheap checks before Microsoft's medium is downloaded (8.2 GB): fail in seconds, not after an hour.

    preflight.py --work DIR --out DIR [--phases a,b]

  kvm        /dev/kvm opens read-write and creates a virtual machine (two ioctls)
  firmware   OVMF with Secure Boot support, as dualrunlib.qemu.firmware() picks it
  memory     the stand-in PC's memory (experiment.PC_MEMORY_MB) and what the host keeps
             beside it (experiment.HOST_RESERVE_MB)
  tools      the programs the harness calls
  disk       free space in the work directory against what the selected phases need
  tpm        swtpm started exactly as ci/winvm.py starts it (winvm.Machine._start_tpm: the
             same flags, the TPM state and socket in the same places under the work
             directory), its socket checked and its control channel asked for its
             capabilities, then stopped. Run 43782185137 failed here, 13 s into the
             installation, after the download.
  qemu       QEMU started as the harness starts it (winvm.Machine.start, with the sizes in
             experiment.py and the options of the installation, of trip 1 (direct, no
             enlightenments), of trips 2 to 5 (the full set, Hyper-V's memory device; trip 5
             with the PC's identity carried and no TPM), of guest-hv-full (the same on a
             layer) and of controller (AHCI, a layer, the basic set)), on empty disks: this
             runner's QEMU accepts every option, the control and serial sockets answer, the
             screen can be pictured and read, QEMU's priority and out-of-memory score took.
             No Windows is involved, so a host that fails only once Windows uses the
             enlightenments is NOT caught here.
             TUR's firmware entry (phase native0b): written by experiment.write_tur_entry
             into a blank copy of this runner's firmware variable template and read back
             (the check fails if it is not there, first, with nothing else changed), then
             the stand-in PC is started once with that store (its firmware must run with
             it; the entry points at a partition the empty disk does not have, so what the
             firmware does with it afterwards is recorded, not judged).
             BootNext (report 5.19, arm A): one entry, in no BootOrder, and BootNext naming it,
             written into another blank copy (which has no BootOrder at all) and read back (the
             check fails only if that write does not read back); then the guest's machine, with
             -no-reboot as every guest start, started once: whether BootNext is gone afterwards,
             which entries the firmware tried in what order, and whether QEMU ended by itself
             (a reset under -no-reboot) are recorded as findings, never a failure. The other
             guest machines run with -no-reboot too, and fail as before if QEMU does not run.
  heartbeat  (never fails the job) one heartbeat line, written to the GitHub check run
             "exp-dualrun heartbeat" (created here; its id is kept in WORK/vm/state.json for
             the phases, with this line as the first of the trail they carry on), and the host
             monitor's first sample in OUT/host-monitor.jsonl.

Every check runs; the result goes to OUT/preflight.json and, as Markdown, to standard
output. Exit 1 if any check failed. On a TPM failure the record holds swtpm's own
output, `aa-status` and the kernel's AppArmor lines; on a QEMU failure, the
end of QEMU's own log.
"""

from __future__ import annotations

import argparse
import fcntl
import json
import os
import pathlib
import shutil
import socket
import struct
import subprocess
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE / "ci"))
sys.dont_write_bytecode = True

import clock  # noqa: E402
import experiment as ex  # noqa: E402  (the machines' sizes, identities and the state file)
import heartbeat  # noqa: E402
import stallcpu  # noqa: E402
from dualrunlib import ovmfvars, qemu  # noqa: E402
from winvm import Machine  # noqa: E402

GIB = 1024 ** 3

# What the work disk must hold, in GiB. The medium is measured; the rest are estimates
# until a run measures them (results.json records disk_allocated_gib after the installation
# and at the end, and every timeline sample has the image's allocation).
ISO_GIB = 7.7            # 8,225,329,152 bytes (26300.9457 evaluation; report section 2)
INSTALLED_GIB = 30       # Windows 11 after Setup, allocated in the sparse 100 GiB image (estimate: 20-30)
LAYERS_GIB = 4           # layers of protected sessions (at most one at a time) and one commit's undo record
MARGIN_GIB = 3           # logs, screenshots, answer medium, firmware variables, TPM state, ESP copies
EXTRA_GIB = {            # scenarios that write more (none of the phases does beyond LAYERS_GIB)
    "states": 3,         # a full hibernation file (Windows' default: 40% of the PC's memory)
    "states-a": 3,       # the same, for the separating run's two passes (report 5.22)
    "states-b": 3,
    "resume-matrix": 3,
    "savedstate": 5,     # the guest's memory saved to a file (up to 6 GiB, zero pages compressed)
    "layers": 3,         # 640 MiB of kept files, committed, undone, and their layers
    "faults": 1,
}
ALL = ex.DEFAULT_PHASES          # what the workflow runs when its input `phases` is empty

KVM_GET_API_VERSION, KVM_CREATE_VM = 0xAE00, 0xAE01
CMD_GET_CAPABILITY = 1          # swtpm's control channel (tpm_ioctl.h): 4-byte command, 8-byte answer


def need_gib(phases: list[str]) -> float:
    return ISO_GIB + INSTALLED_GIB + LAYERS_GIB + MARGIN_GIB + sum(EXTRA_GIB.get(name, 0) for name in phases)


def check_kvm() -> dict:
    try:
        fd = os.open("/dev/kvm", os.O_RDWR | os.O_CLOEXEC)
    except OSError as error:
        return {"ok": False, "error": f"/dev/kvm: {error}"}
    try:
        version = fcntl.ioctl(fd, KVM_GET_API_VERSION, 0)
        vm = fcntl.ioctl(fd, KVM_CREATE_VM, 0)
        os.close(vm)
        return {"ok": version == 12, "api_version": version, "created_a_vm": True}
    except OSError as error:
        return {"ok": False, "error": f"KVM ioctl: {error}"}
    finally:
        os.close(fd)


def check_firmware() -> dict:
    try:
        found = qemu.firmware()
    except FileNotFoundError as error:
        return {"ok": False, "error": str(error)}
    return {"ok": True, **found,
            "note": None if found.get("vars_enrolled") else
            "no variables with Microsoft's keys: controller's secure-boot case will be recorded as not run"}


def check_memory() -> dict:
    total_kb = int(next(line.split()[1] for line in pathlib.Path("/proc/meminfo").read_text().splitlines()
                        if line.startswith("MemTotal")))
    total = total_kb / 1024 / 1024
    needed = (ex.PC_MEMORY_MB + ex.HOST_RESERVE_MB) / 1024
    return {"ok": total >= needed - 0.5, "total_gib": round(total, 1), "needed_gib": round(needed, 1),
            "pc": {"cpus": ex.PC_CPUS, "memory_mb": ex.PC_MEMORY_MB},
            "guest": {"cpus": ex.GUEST_CPUS, "memory_mb": ex.GUEST_MEMORY_MB},
            "processors": os.cpu_count(),
            "note": None if (os.cpu_count() or 0) > ex.PC_CPUS else
            f"the stand-in PC's {ex.PC_CPUS} processors leave none to the host on this runner"}


def check_tools() -> dict:
    names = ["qemu-system-x86_64", "swtpm", "tesseract", "xorriso", "sgdisk", "mkfs.ext4", "mcopy", "losetup",
             "dmsetup", "qemu-img"]
    missing = [name for name in names if shutil.which(name) is None]
    return {"ok": not missing, "missing": missing}


def check_disk(work: pathlib.Path, phases: list[str]) -> dict:
    free = shutil.disk_usage(work).free / GIB
    need = need_gib(phases)
    return {"ok": free >= need, "free_gib": round(free, 1), "needed_gib": round(need, 1),
            "made_of": {"medium": ISO_GIB, "installed_windows_estimate": INSTALLED_GIB, "layers": LAYERS_GIB,
                        "margin": MARGIN_GIB, "extras": {n: EXTRA_GIB[n] for n in phases if n in EXTRA_GIB}}}


def ask_capabilities(path: pathlib.Path) -> dict:
    """swtpm's control channel answers CMD_GET_CAPABILITY with 8 bytes (what QEMU asks first)."""
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
            sock.settimeout(5)
            sock.connect(str(path))
            sock.sendall(struct.pack(">I", CMD_GET_CAPABILITY))
            data = b""
            while len(data) < 8:
                chunk = sock.recv(8 - len(data))
                if not chunk:
                    break
                data += chunk
        return {"answered": len(data) == 8, "bytes": data.hex()}
    except OSError as error:
        return {"answered": False, "error": str(error)}


def run_text(*argv: str) -> str:
    try:
        return subprocess.run(argv, capture_output=True, text=True, timeout=20).stdout
    except (OSError, subprocess.TimeoutExpired) as error:
        return f"({error})"


def check_tpm(work: pathlib.Path, out: pathlib.Path) -> dict:
    # The same layout as an experiment session: run/<tag>/swtpm.sock and the state under WORK/vm,
    # swtpm's log and error output under OUT/sessions/<tag>.
    tag = "preflight-tpm"
    run = work / "vm" / "run" / tag
    state = work / "vm" / "tpm-preflight"
    logs = out / "sessions" / tag
    machine = Machine(f"pc-{tag}", {}, logs, run, state)
    started = time.time()
    record: dict = {"socket": str(run / "swtpm.sock"), "state": str(state), "logs": str(logs.relative_to(out))}
    try:
        machine._start_tpm()
        record["socket_after_s"] = round(time.time() - started, 2)
        record["swtpm_running"] = machine.swtpm is not None and machine.swtpm.poll() is None
        record["control_channel"] = ask_capabilities(run / "swtpm.sock")
        record["ok"] = record["swtpm_running"] or record["control_channel"]["answered"]
    except Exception as error:  # noqa: BLE001
        record["ok"] = False
        record["error"] = str(error)[-1500:]
    finally:
        machine._stop_tpm()
        machine.agent.log.close()
    for name in ("swtpm.stderr", "swtpm.log"):
        path = logs / name
        if path.exists():
            record[name] = path.read_text(errors="replace")[-1500:]
    if not record["ok"]:
        record["aa_status"] = run_text("sudo", "aa-status")[-3000:]
        record["kernel_apparmor"] = [line for line in run_text("sudo", "dmesg").splitlines()
                                     if "apparmor" in line.lower()][-20:]
        record["swtpm_version"] = run_text("swtpm", "--version").strip()
    shutil.rmtree(state, ignore_errors=True)
    shutil.rmtree(run, ignore_errors=True)
    return record


BOOT_NEXT_TAG = "guest-boot-next"

# How each guest machine of these checks differs from trip-1's real guest start (direct, generic identity, no
# enlightenments, no memory device, a fresh guest TPM, NVMe, -no-reboot; its store a mirror of the PC's (the
# blank template, the PC's entries and BootOrder, BootNext = Windows' entry); a real EFI system partition whose
# \EFI\Microsoft\Boot\bootmgfw.efi is started).
_EMPTY = "an empty 1 GiB disk (no EFI system partition, nothing to start); observed for about 11 s"
AGAINST_TRIP_1 = {
    "guest-plain": f"trip-1's configuration and a fresh guest TPM; store: the blank template as it is (no entries, no "
                   f"BootOrder, no BootNext); {_EMPTY}",
    "guest-trip-5": f"trip-5's configuration: carried identity, NO TPM, the full set and the memory device; store: the "
                    f"blank template; {_EMPTY}",
    "guest-hv-full-layer": f"the full set and the memory device, a qcow2 layer, the guest TPM (used once already here); "
                           f"store: the blank template; {_EMPTY}",
    "guest-ahci-layer": f"AHCI, the basic set, a qcow2 layer, the guest TPM; store: the blank template; {_EMPTY}",
    BOOT_NEXT_TAG: f"trip-1's configuration but NO TPM; store: the blank template with one unloadable entry in no "
                   f"BootOrder and BootNext naming it; {_EMPTY}",
}


def write_boot_next_probe(path: pathlib.Path, esp: dict, number: int = 0x00D0) -> dict:
    """One entry (TUR's description, for the partition `esp`) and BootNext naming it, written into the store at
    `path` with the launcher's own writer (dualrunlib/ovmfvars.py), and read back from the file: the entry with
    the value written, BootNext = that entry, nothing else changed (the template's blank store has no BootOrder,
    and none is written: the entry is in no BootOrder, so a firmware that starts it first did so for BootNext).
    `written` is False, with why, if any of that does not hold; never raises."""
    record: dict = {"entry": f"{number:04X}", "in_boot_order": False, "written": False}
    try:
        original = path.read_bytes()
        before = ovmfvars.current(original)
        record["boot_order_before"] = ovmfvars.boot_entries(original)["boot_order"] if "BootOrder" in before \
            else "absent"
        value = ovmfvars.load_option(ex.TUR_ENTRY_DESCRIPTION, esp["index"], esp["part_guid"], esp["first_lba"],
                                     esp["sectors"])
        data = bytearray(original)
        ovmfvars.set_variable(data, f"Boot{number:04X}", value)
        ovmfvars.set_boot_next(data, number)
        path.write_bytes(data)
        back = path.read_bytes()
        now = ovmfvars.current(back)
    except Exception as error:  # noqa: BLE001  (ovmfvars.VarsError: not a store, or full)
        record["error"] = f"not written: {type(error).__name__}: {error}"[:300]
        return record
    problems = []
    if now.get(f"Boot{number:04X}") != value:
        problems.append(f"Boot{number:04X} is not there with the value written")
    if ovmfvars.boot_next(back) != number:
        problems.append(f"BootNext does not read back as {number:04X}")
    other = sorted(k for k in set(now) | set(before) if k not in (f"Boot{number:04X}", "BootNext")
                   and now.get(k) != before.get(k))
    if other:
        problems.append(f"other variables differ: {other[:5]}")
    if problems:
        record["error"] = "written, but not as intended when read back: " + "; ".join(problems)
        return record
    record.update(written=True, boot_next=f"{number:04X}",
                  verified="read back from the file: the entry, BootNext naming it, nothing else changed")
    return record


CLOCK_TAG = "pc-clock-"


def clock_machines(native: dict, conditions: list[str], variables) -> list[tuple]:
    """The stand-in PC of every condition of the clock run but today's (the machine above), started once before the download:
    a processor option this QEMU or this host refuses must not be found an hour later. A probe with the invariant time
    counter is not among them: the run does without it if it fails."""
    return [(CLOCK_TAG + name, dict(native, vars=variables(f"clock-{name}"), **clock.machine(name)), "tpm-pc")
            for name in conditions if name != clock.TODAY]


def check_qemu(work: pathlib.Path, out: pathlib.Path, conditions: list[str] = ()) -> dict:
    """Start QEMU five times on empty disks, each as ci/experiment.py configures it, for a few seconds."""
    import watchdog
    try:
        found = qemu.firmware()
    except FileNotFoundError as error:
        return {"ok": False, "error": str(error)}
    vm = work / "vm" / "preflight-qemu"
    shutil.rmtree(vm, ignore_errors=True)
    vm.mkdir(parents=True)
    disk, layer, cds = vm / "disk.img", vm / "layer.qcow2", [vm / "cd0.iso", vm / "cd1.iso"]
    for path, size in ((disk, 1024 ** 3), (cds[0], 1024 ** 2), (cds[1], 1024 ** 2)):
        with open(path, "wb") as handle:
            handle.truncate(size)
    made = subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-b", str(disk), "-F", "raw", str(layer)],
                          capture_output=True, text=True)
    if made.returncode != 0:
        return {"ok": False, "error": f"qemu-img create: {made.stderr.strip()[-400:]}"}

    def variables(name: str) -> str:
        path = vm / f"vars-{name}.fd"
        shutil.copyfile(found["vars_blank"], path)
        return str(path)

    # As Experiment.install() builds the stand-in PC: NVMe disk, two CD drives, no enlightenments.
    install = {"memory_mb": ex.PC_MEMORY_MB, "cpus": ex.PC_CPUS, "code": found["code"], "vars": variables("install"),
               "identity": ex.PC_IDENTITY, "hyperv": [],
               "disk": {"path": str(disk), "format": "raw", "controller": "nvme", "serial": ex.PC_DISK_SERIAL,
                        "bootindex": 1},
               "net": {"restrict": True, "mac": ex.PC_MAC},
               "cdroms": [{"path": str(cds[0]), "bootindex": 0}, {"path": str(cds[1])}]}
    # As Experiment.start_guest() builds TUR's guest in the phases: each with exactly one enlightenment
    # set (no fallback), no sleep states.
    has_balloon = '"hv-balloon"' in run_text("qemu-system-x86_64", "-device", "help")
    # -no-reboot as every guest start of the harness (report 5.19): a machine whose firmware resets it before
    # anything is started ends QEMU here and fails this check, because every guest start of the run would then
    # end the same way. (The BootNext machine below records that as a finding instead.)
    guest = {"memory_mb": ex.GUEST_MEMORY_MB, "cpus": ex.GUEST_CPUS, "code": found["code"],
             "identity": ex.GUEST_IDENTITY, "hyperv_auto": False, "hyperv": [], "no_sleep_states": True,
             "no_reboot": True, "balloon": False, "net": {"restrict": True, "mac": ex.GUEST_MAC}, "usb_disks": []}
    machines = [
        ("install", install, "tpm-pc"),
        # Trip 1 (as guest-plain of run 48592965021): direct, no enlightenments, no memory device.
        ("guest-plain", dict(guest, vars=variables("guest"), disk={
            "path": str(disk), "format": "raw", "controller": "nvme", "serial": ex.GUEST_DISK_SERIAL}), "tpm-guest"),
        # Trip 5: direct, the full set and the memory device, the PC's identity carried, NO TPM.
        ("guest-trip-5", dict(guest, vars=variables("trip5"), identity=ex.PC_IDENTITY, hyperv=qemu.HYPERV_SETS[0],
                              balloon=has_balloon, net={"restrict": True, "mac": ex.PC_MAC},
                              disk={"path": str(disk), "format": "raw", "controller": "nvme",
                                    "serial": ex.PC_DISK_SERIAL}), None),
        # Phase guest-hv-full: a protected session (a qcow2 layer), the full set, the memory device.
        ("guest-hv-full-layer", dict(guest, vars=variables("full"), hyperv=qemu.HYPERV_SETS[0], balloon=has_balloon,
                                     disk={"path": str(layer), "format": "qcow2", "controller": "nvme",
                                           "serial": ex.GUEST_DISK_SERIAL}), "tpm-guest"),
        # Phase controller: a protected session on the AHCI controller (here with the basic set).
        ("guest-ahci-layer", dict(guest, vars=variables("ahci"), hyperv=qemu.HYPERV_SETS[1], disk={
            "path": str(layer), "format": "qcow2", "controller": "ahci", "serial": ex.GUEST_DISK_SERIAL}), "tpm-guest"),
    ]
    # Phase native0b's mechanism before the download: TUR's entry in a blank copy of the same template, read
    # back, and the stand-in PC (as a native start: no CD drives) started once with it.
    tur_vars = pathlib.Path(variables("tur-entry"))
    esp = {"index": 1, "part_guid": "00000000-0000-4000-8000-0000000000e5", "first_lba": 2048, "sectors": 204800}
    tur = ex.write_tur_entry(tur_vars, esp)
    native = {k: v for k, v in install.items() if k != "cdroms"}
    # With the second serial port of the resume matrix (report 5.30): does this QEMU take it?
    native.update(vars=str(tur_vars), second_channel=True, disk={k: v for k, v in install["disk"].items() if k != "bootindex"})
    machines.append(("pc-tur-entry", native, "tpm-pc"))
    machines += clock_machines(native, conditions, variables)
    # Arm A's mechanism (report 5.19): BootNext, written into a blank copy of the template (no BootOrder: the
    # case that stopped run 48646976259) with one entry outside any BootOrder, read back, and the guest's machine
    # started once with it.
    next_vars = pathlib.Path(variables("boot-next"))
    boot_next = write_boot_next_probe(next_vars, esp)
    machines.append((BOOT_NEXT_TAG, dict(guest, vars=str(next_vars), disk={
        "path": str(disk), "format": "raw", "controller": "nvme", "serial": ex.GUEST_DISK_SERIAL}), None))
    record: dict = {"machines": {}, "tur_entry": tur, "boot_next": boot_next}
    for tag, cfg, tpm in machines:
        name = f"preflight-qemu-{tag}"
        logs, run = out / "sessions" / name, work / "vm" / "run" / name
        entry: dict = {"logs": str(logs.relative_to(out))}
        machine = Machine(name, cfg, logs, run, vm / tpm if tpm else None)
        started = time.time()
        try:
            machine.start()
            entry["started_after_s"] = round(time.time() - started, 1)
            entry["hyperv"] = machine.hyperv_used
            entry["balloon_device"] = bool(machine.cfg.get("balloon"))
            entry["qemu_priority"] = machine.oom
            text = ""
            if machine.alive():
                entry["status"] = machine.qmp.command("query-status").get("status")
                time.sleep(8)                               # the firmware's first screen
                picture, text = machine.screenshot("preflight", keep=True)
                machine.key("ret")
                entry["screen_picture"] = picture is not None
                entry["screen_text"] = text[:200]
                entry["screen_reads_as"] = watchdog.classify(text)
                entry["cpu_s"] = machine.cpu_seconds()
                if tag.startswith(CLOCK_TAG):
                    entry["invariant_tsc"] = stallcpu.invariant_tsc(machine)
            entry["alive_at_end"] = machine.alive()
            entry["ok"] = bool(entry["alive_at_end"] and entry.get("status") == "running" and entry.get("screen_picture"))
            if tag.startswith("guest-") and not entry["alive_at_end"]:
                # Under -no-reboot a reset by the guest's firmware ends QEMU: a FINDING (report 5.20: the harness
                # starts the guest again on the same store), never a failure. Any other end still fails.
                event = getattr(machine, "exit_event", lambda: None)()
                entry["qemu_exit_event"] = event
                if (event or {}).get("reason") == "guest-reset":
                    entry["ok"] = True
                    entry["finding"] = (f"the firmware reset the machine (QEMU's SHUTDOWN reason guest-reset) "
                                        f"{(getattr(machine, 'early_exit', None) or {}).get('after_s', 'within 11')} s "
                                        f"after its start, on a fresh store; tpm: {bool(tpm)}")
            if clock.split(tag.removeprefix(CLOCK_TAG))[0] == clock.INVTSC and entry.get("invariant_tsc") is not True:
                # QEMU starts all the same and only warns: such a run would measure today's clock under another name.
                entry["ok"], entry["error"] = False, "QEMU does not offer the invariant time counter on this host"
            if tag == BOOT_NEXT_TAG:
                entry["firmware_tried"] = watchdog.firmware_lines(text)
                entry["ok"] = True              # what the firmware does is a finding here, never a failure
        except Exception as error:  # noqa: BLE001
            # The BootNext machine: whatever happens is a finding, not a failure.
            entry["ok"] = tag == BOOT_NEXT_TAG
            entry["error"] = f"{type(error).__name__}: {error}"[-1200:]
        finally:
            try:
                machine.kill()
            except Exception as error:  # noqa: BLE001
                entry["kill_error"] = str(error)[:200]
            machine.agent.log.close()
        log = logs / "qemu.log"
        if not entry["ok"] and log.exists():
            entry["qemu.log"] = log.read_text(errors="replace")[-1500:]
        if tag in AGAINST_TRIP_1:
            entry["differs_from_trip_1"] = AGAINST_TRIP_1[tag]
        record["machines"][tag] = entry
        shutil.rmtree(run, ignore_errors=True)
    # Whether these checks can show a reset that the firmware does once per fresh store (report 5.20): each guest
    # machine starts on a fresh copy of the blank template; none has anything the firmware could start.
    record["fresh_store_resets"] = {tag: entry.get("finding") for tag, entry in record["machines"].items()
                                    if tag.startswith("guest-")}
    record["fresh_store_resets_can_show"] = (
        "a reset the firmware does on a fresh store before or without starting a boot loader, within about 11 s, "
        "with or without a TPM; NOT one tied to starting a loader or done by Windows' boot manager or Windows "
        "(no machine here has a loadable boot target): trip-1's guest start is the first place for those")
    if tur.get("written"):
        # What this firmware did with the store (recorded only: the entry's partition does not exist here).
        tur["after_the_firmware_ran"] = ex.tur_entry_status(ex.Experiment.vars_digest(tur_vars),
                                                            dict(tur, stage="preflight"))
    if boot_next.get("written"):
        # Recorded, never judged: whether the firmware spent BootNext, and which entries it tried, in order.
        machine = record["machines"].get(BOOT_NEXT_TAG) or {}
        try:
            after = next_vars.read_bytes()
            boot_next["after_the_firmware_ran"] = {
                "boot_next_gone": "BootNext" not in ovmfvars.current(after),
                "boot_entries": ovmfvars.boot_entries(after),
                "firmware_tried": machine.get("firmware_tried"),
                "tried_the_boot_next_entry_first": bool(machine.get("firmware_tried"))
                and machine["firmware_tried"][0].get("number") == boot_next["entry"],
                "qemu_ended_by_itself": machine.get("alive_at_end") is False or "error" in machine,
                "qemu_exit_reason": machine.get("qemu_exit_reason")}
        except Exception as error:  # noqa: BLE001
            boot_next["after_the_firmware_ran"] = {"error": f"{type(error).__name__}: {error}"[:200]}
    record["ok"] = all(entry["ok"] for entry in record["machines"].values()) and bool(tur.get("written")) \
        and bool(boot_next.get("written"))
    if not tur.get("written"):
        record["error"] = f"TUR's firmware entry: {tur.get('error')}"
    elif not boot_next.get("written"):
        record["error"] = f"BootNext: {boot_next.get('error')}"
    shutil.rmtree(vm, ignore_errors=True)
    return record


def check_powershell(work: pathlib.Path) -> dict:
    """The agent and every script sent to it, read by PowerShell's own parser (nothing is run). A mistake in the agent
    would otherwise show only as a Windows that never answers, half an hour into the run. PowerShell 7 reads a little
    more than Windows PowerShell 5.1 does, so this finds mistakes and does not prove their absence. A runner without
    `pwsh` is reported and does not fail."""
    if shutil.which("pwsh") is None:
        return {"ok": True, "not_checked": "no pwsh on this runner"}
    import guestscripts
    folder = work / "vm" / "preflight-ps"
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    shutil.copyfile(ex.HERE / "guest" / "agent.ps1", folder / "agent.ps1")
    for name, value in vars(guestscripts).items():
        if name.isupper() and isinstance(value, str):
            (folder / f"{name}.ps1").write_text(value)
    (folder / "check.ps1").write_text(PARSE_ALL)
    done = subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-File", str(folder / "check.ps1"), str(folder)],
                          capture_output=True, text=True, timeout=120)
    files = len(list(folder.glob("*.ps1")))
    shutil.rmtree(folder, ignore_errors=True)
    return {"ok": done.returncode == 0, "files": files, "said": (done.stdout + done.stderr).strip()[-1200:]}


PARSE_ALL = r"""param([string]$folder)
$bad = 0
foreach ($file in Get-ChildItem $folder -Filter *.ps1) {
    $tokens = $null; $errors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref]$tokens, [ref]$errors)
    foreach ($e in $errors) { $bad++; "$($file.Name) line $($e.Extent.StartLineNumber): $($e.Message)" }
}
"$bad mistake(s)"
exit [Math]::Min(1, $bad)
"""


def check_heartbeat(work: pathlib.Path, out: pathlib.Path, env: dict) -> dict:
    """One heartbeat line now (creates the check run) and the host monitor's first sample. Never fails the job."""
    state = ex.load_state(work / "vm")
    try:
        beat = heartbeat.Heartbeat("preflight", out, work, check_run_id=state.get("check_run_id"), env=env,
                                   echo=False)     # the line is in this check's record (printed below)
        beat.note(doing="checks before the download")
        record = beat.self_test()
        if beat.check_run_id is not None:
            state["check_run_id"] = beat.check_run_id
        state["heartbeat_history"] = beat.carried()      # the first line of the trail (redacted)
        ex.save_state(work / "vm", state)
    except Exception as error:  # noqa: BLE001
        record = {"error": f"{type(error).__name__}: {error}"[:300]}
    monitor = out / "host-monitor.jsonl"
    record["monitor_file"] = monitor.exists() and monitor.stat().st_size > 0
    # Reported, never a failure: the heartbeat is best effort by design.
    record["ok"] = True
    return record


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--work", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--phases", default="")
    parser.add_argument("--clock-conditions", type=ex.clock_argument, default=[], help="as experiment.py's (report 5.32)")
    args = parser.parse_args()
    work, out = pathlib.Path(args.work), pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    # The token is for the heartbeat only: out of the environment before swtpm and QEMU start.
    env = dict(os.environ)
    os.environ.pop("GITHUB_TOKEN", None)
    phases = [n.strip() for n in args.phases.split(",") if n.strip()] or ALL
    checks = {"kvm": check_kvm(), "firmware": check_firmware(), "memory": check_memory(), "tools": check_tools(),
              "disk": check_disk(work, phases), "powershell": check_powershell(work), "tpm": check_tpm(work, out), "qemu": check_qemu(work, out, args.clock_conditions),
              "heartbeat": check_heartbeat(work, out, env)}
    if args.clock_conditions:
        checks["clock_run"] = {"ok": "resume-matrix" in phases, "conditions": args.clock_conditions,
                               "note": None if "resume-matrix" in phases else "the clock run is phase resume-matrix: select it"}
    failed = [name for name, value in checks.items() if not value.get("ok")]
    (out / "preflight.json").write_text(json.dumps({"failed": failed, "checks": checks}, indent=1) + "\n")
    print("## Checks before the download\n")
    print("| Check | Result | Details |\n|---|---|---|")
    for name, value in checks.items():
        details = {k: v for k, v in value.items()
                   if k not in ("ok", "aa_status", "kernel_apparmor", "swtpm.log", "monitor_sample")}
        text = json.dumps(details, default=str).replace("|", "\\|")[:400]
        print(f"| {name} | {'ok' if value.get('ok') else '**FAILED**'} | {text} |")
    print()
    if failed:
        print(f"**Not downloaded, not started:** {', '.join(failed)} failed. The full record is preflight.json "
              "in the artifact.\n")
        tpm = checks["tpm"]
        if not tpm.get("ok"):
            print("### swtpm\n\n```text")
            for key in ("error", "swtpm.stderr", "swtpm.log", "swtpm_version"):
                if tpm.get(key):
                    print(f"{key}: {tpm[key]}")
            print("kernel AppArmor lines:")
            print("\n".join(tpm.get("kernel_apparmor") or ["(none)"]))
            print("aa-status:")
            print(tpm.get("aa_status", "")[-1500:])
            print("```\n")
        for tag, entry in (checks["qemu"].get("machines") or {}).items():
            if not entry.get("ok"):
                print(f"### QEMU, started as `{tag}`\n\n```text")
                print(json.dumps({k: v for k, v in entry.items() if k != "qemu.log"}, default=str))
                print(entry.get("qemu.log", "(no qemu.log)"))
                print("```\n")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
