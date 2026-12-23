#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Turn the experiment's results.json into results.md (tables first, then each scenario's record).

    summary.py OUT_DIR
"""

from __future__ import annotations

import json
import pathlib
import sys


def cell(value) -> str:
    if value is None:
        return "–"
    if isinstance(value, bool):
        return "yes" if value else "no"
    text = json.dumps(value) if isinstance(value, (dict, list)) else str(value)
    return text.replace("|", "\\|").replace("\n", " ")[:260]


def table(header: list[str], rows: list[list]) -> list[str]:
    lines = ["| " + " | ".join(header) + " |", "|" + "---|" * len(header)]
    lines += ["| " + " | ".join(cell(v) for v in row) + " |" for row in rows]
    return lines + [""]


def phase_status(p: dict) -> str | None:
    """"ran", or what happened instead, with its reason (Experiment.did_not_do_its_work, skip_reason)."""
    return p.get("status") if not p.get("reason") else f"{p.get('status')}: {p['reason']}"


def progress_reports(p: dict) -> str | None:
    """How the heartbeat's calls to GitHub went. Run 48697718409's table showed "accepted" beside a refused phase,
    which read as if the phase had been."""
    beat = p.get("heartbeat")
    if not beat:
        return None
    return f"{beat.get('accepted', 0)} of {beat.get('calls', 0)} calls taken, {beat.get('errors', 0)} errors"


NOT_TESTED = "not tested"


def refusal_cell(record: dict, refused: str, left: str) -> str | bool:
    """Whether the check-list refused, only where Windows had left a saved session for it to refuse."""
    if record.get(refused):
        return True
    if record.get(left) == "hibernated":
        return False
    return NOT_TESTED if left not in record else f"{NOT_TESTED}: no saved session on the disk ({record[left]})"


def button_cell(record: dict) -> str:
    """The sessions that the POWER BUTTON left on the disk (Fast Startup on), under their own name: run 51222898415's
    table called one a refused hibernation, and no hibernation had been asked for."""
    return "; ".join(f"after {s.get('start')}: {'refused' if s.get('refused') else 'NOT REFUSED'}"
                     for s in record.get("saved_by_the_power_button") or []) or "none"


def resume_cell(record: dict) -> str | float:
    resume = record.get("native_resume")
    if not resume:
        return f"{NOT_TESTED}: not started"
    if resume.get("start_to_agent_s") is None:
        gone = resume.get("no_agent") or {}
        return f"never (given up after {gone.get('after_s')} s" + (f"; {gone['state']}" if gone.get("state") else "") + ")"
    return resume["start_to_agent_s"]


def locked_cell(record: dict) -> str | bool:
    """Whether `shutdown` after the resume answered 1271 (locked): only when Windows was there to be asked."""
    after = record.get("shutdown_after_resume") or {}
    if after.get("locked_at_end") is not None:
        return True
    asked = [r for r in after.get("end_requests") or [] if r.get("how") == "shutdown"]
    if not asked:
        return f"{NOT_TESTED}: no resumed Windows was asked to shut down"
    if "exit" not in asked[0]:
        return f"no answer ({asked[0].get('answer') or asked[0].get('error')})"
    return f"no (exit {asked[0]['exit']})"


def outside_writes(s: dict):
    """Writes outside Windows' partitions: the direct session's count at detach, a protected one's in its layer."""
    dropped = (s.get("detach") or {}).get("dropped_writes")
    if dropped is None:
        dropped = (s.get("discard") or {}).get("layer_outside_windows") or (s.get("commit") or {}).get("outside_windows")
    if not isinstance(dropped, dict):
        return None
    if dropped.get("errors"):
        return f"not counted: {dropped['errors'][0]}"
    return f"{dropped.get('sectors')} sectors" + (f", {dropped['writes']} writes" if dropped.get("writes") is not None else "")


def priority(s: dict):
    p = s.get("qemu_priority") or {}
    if not p:
        return None
    return f"{p.get('nice')} ({p.get('process_name')}), oom {p.get('read_back')}"


def changes(entry: dict | None) -> str:
    """One boot-state difference in a few words (the lists themselves are in results.json)."""
    if not entry:
        return ""
    if entry.get("not_taken"):
        return f"not taken: {entry['not_taken']}"
    if "since" not in entry:
        return "reference"
    parts = []
    if entry.get("esp_compared") is False:
        parts.append("boot partition not compared")
    for key, label in (("esp_added", "added"), ("esp_removed", "removed"), ("esp_changed", "changed")):
        if entry.get(key):
            parts.append(f"{label}: {', '.join(name.rsplit('/', 1)[-1] for name in entry[key])}")
    for key, label in (("bcd_added", "BCD objects added"), ("bcd_removed", "BCD objects removed"),
                       ("bcd_changed", "BCD objects changed")):
        if entry.get(key):
            parts.append(f"{label}: {len(entry[key])}")
    if "bcd_firmware_display_order_after" in entry:
        parts.append("BCD firmware display order changed")
    for store, label in (("pc_vars", "PC boot variables"), ("guest_vars", "guest boot variables"),
                         ("session_vars", "session's own boot variables")):
        names = entry.get(f"{store}_changed")
        if names:
            parts.append(f"{label}: {', '.join(names[:8])}{' …' if len(names) > 8 else ''}")
        if f"{store}_boot_after" in entry:
            parts.append(f"{label}: boot entries changed")
    if entry.get("guest_vars_only"):
        return "reference for the guest's variables (" + (" ".join(
            (entry.get("guest_vars_boot") or {}).get("boot_order") or []) or "no BootOrder") + ")"
    return "; ".join(parts) or "nothing"


# The vendor GUIDs of a store's names in results.json ("<name>-<guid>"): UEFI's global variables, which hold the
# boot entries, and the one the firmware keeps its monotonic counter under. The second is believed to be edk2's
# (gMtcVendorGuid); it was not checked against edk2's source.
GLOBAL_GUID = "8be4df61-93ca-11d2-aa0d-00e098032b8c"
FIRMWARE_COUNTER = "MTC-eb704011-1402-11d3-8e77-00a0c969723b"


def other_variables(entry: dict | None) -> str:
    """Firmware variables outside the global ones that a start changed (`*_all_changed`; changes() shows the global
    ones). Apart, because the two mean different things: a changed boot variable is Windows or the firmware
    rewriting the boot entries; the firmware's own counter moved in every native start of run 48697718409, and by
    itself says nothing about Windows."""
    entry = entry or {}
    parts = []
    for store, label in (("pc_vars", "PC"), ("guest_vars", "guest")):
        names = [n for n in entry.get(f"{store}_all_changed") or [] if not n.lower().endswith(GLOBAL_GUID)]
        others = [n for n in names if n != FIRMWARE_COUNTER]
        if FIRMWARE_COUNTER in names:
            parts.append(f"{label}: the firmware's own counter moved (MTC)")
        if others:
            parts.append(f"{label}: OTHER variables changed: {', '.join(others[:8])}{' …' if len(others) > 8 else ''}")
    return "; ".join(parts)


def tur_entry(entry: dict | None) -> str:
    """Where TUR's entry stands in the PC's BootOrder after a start (phase native0b on)."""
    status = (entry or {}).get("tur_entry")
    if not status:
        return ""
    if not status.get("exists"):
        return f"Boot{status.get('number')} GONE" + (f" ({status['note']})" if status.get("note") else "")
    position = status.get("position")
    where = "not in BootOrder" if position is None else f"{position + 1} of {status.get('of')}"
    return (f"Boot{status.get('number')} {where}" + ("" if status.get("same_value") else ", value CHANGED")
            + ("" if position == 0 else f"; first: {status.get('first')}"))


def device_change(facts: dict) -> str | None:
    """Known devices added and gone since the start before (the lists are in results.json)."""
    changes = (facts or {}).get("devices_changes") or {}
    if "known_added" not in changes:
        return None
    return f"+{len([d for d in changes['known_added'] if not d.startswith('...')])} / -{len([d for d in changes['known_gone'] if not d.startswith('...')])}"


def early(s: dict) -> str | None:
    screens = s.get("early_screens") or {}
    if not screens:
        return None
    found = screens.get("repair_screens") or []
    return f"{screens.get('samples')} to {screens.get('to_s')} s" + (
        f"; REPAIR: {', '.join(sorted({r['name'] for r in found}))}" if found else "; none")


def loaded(s: dict) -> str | None:
    """The entry the firmware loaded at this start, by its own line on the first early sample naming one."""
    found = s.get("firmware_loaded") or {}
    if not found:
        return None
    if found.get("number"):
        return f"{found['number']} {found.get('description') or ''}".strip() + f" ({found.get('at_s')} s)"
    return f"not read: {found.get('not_read')}"


def store_names(names) -> str:
    return ", ".join(names or []) or "none"


def guest_store_rows(sessions: list) -> list[list]:
    """Per guest session (report 5.19, arm A; one store per session, restarts included, report 5.20): how its
    store was built, BootNext, the entry the firmware loaded, the store after the session against the mirror of
    its first start, and each restart with BootNext before re-arming."""
    rows = []
    for s in sessions:
        store = s.get("guest_store")
        if s.get("kind") != "guest" or store is None:
            continue
        after = store.get("after_session") or {}
        windows = store.get("windows_entry") or {}
        restarts = "; ".join(f"{r.get('when')}: BootNext {r.get('boot_next_before_rearm', '?')}, "
                             f"{r.get('rearmed') or r.get('rearm_error') or 'not started again'}"
                             for r in s.get("guest_restarted_itself") or []) or "none"
        rows.append([s.get("tag"), store.get("built_as"), store.get("mirror_sha256"),
                     f"{store.get('boot_next')} {windows.get('description') or ''}".strip()
                     if store.get("boot_next") else store.get("mirror_error"),
                     loaded(s), after.get("boot_next_gone") if after else None,
                     store_names(after.get("added")) if after else None,
                     store_names(after.get("removed")) if after else None,
                     store_names(after.get("changed")) if after else None,
                     "boot entries changed" if after.get("boot_after") else ("same" if after else None), restarts])
    return rows


def end_steps(s: dict) -> str:
    """Every end request in order, with its time and answer."""
    steps = []
    for r in s.get("end_requests") or []:
        answer = (f" exit {r['exit']}" if "exit" in r else "") + (f" ({r['answer']})" if r.get("answer") not in (None, "sent") else "") \
            + (f" error: {r['error'][:60]}" if r.get("error") else "")
        forced = " /f" if r.get("command") else ""
        steps.append(f"{r.get('how')}{forced} at {r.get('at_s')} s{answer}")
    probe = s.get("end_probe")
    if probe:
        steps.append(f"probe at {probe.get('at_s')} s: {'going down' if probe.get('going_down') else 'no sign'}")
    return "; ".join(steps)


def host_section(meta: dict, out: pathlib.Path) -> list[str]:
    """The host, prominently (report 5.22: the `states` failures of run 48674813843 came on an AMD host, the two
    successes before on Intel): processor, kernel, its virtualisation flags, and the steal the monitor saw."""
    steal = []
    path = out / "host-monitor.jsonl"
    if path.exists():
        for line in path.read_text(errors="replace").splitlines():
            try:
                value = json.loads(line).get("host_steal_pct")
            except ValueError:
                continue
            if isinstance(value, (int, float)):
                steal.append(value)
    lines = ["## The host", ""]
    lines += table(["Item", "Value"], [
        ["Processor", f"{meta.get('cpu')} ({meta.get('cpu_vendor') or '?'}), {meta.get('host_cpus')} processors, "
                      f"{meta.get('host_memory_mb')} MiB"],
        ["Kernel", meta.get("kernel")],
        ["Virtualisation flags", " ".join(meta.get("cpu_flags_of_interest") or []) or meta.get("host")],
        ["Steal (host monitor, every 30 s)", f"most {max(steal)} %, mean {round(sum(steal) / len(steal), 2)} %, "
                                             f"{len(steal)} samples" if steal else "not sampled"],
    ])
    return lines


def monitor_digest(out: pathlib.Path) -> list[str]:
    """The host monitor (ci/heartbeat.py) in a few figures: the least memory, the most swap, load and QEMU."""
    path = out / "host-monitor.jsonl"
    if not path.exists():
        return []
    records = []
    for line in path.read_text(errors="replace").splitlines():
        try:
            records.append(json.loads(line))
        except ValueError:
            continue
    if not records:
        return []

    def extreme(key, pick):
        values = [r[key] for r in records if isinstance(r.get(key), (int, float))]
        return pick(values) if values else None

    alarms = [line for r in records for line in (r.get("dmesg_alarm") or [])]
    lines = ["## The host while the phases ran (host-monitor.jsonl)", ""]
    lines += table(["Item", "Value"], [
        ["Samples", f"{len(records)}, {records[0].get('utc')} to {records[-1].get('utc')}"],
        ["Least memory available (GiB)", extreme("mem_available_gib", min)],
        ["Most swap used (GiB)", extreme("swap_used_gib", max)],
        ["Highest 1-minute load", extreme("load1", max)],
        ["Most memory stall, some/full avg10 (%)", f"{extreme('memory_some10', max)} / {extreme('memory_full10', max)}"],
        ["Most processor stall, some avg10 (%)", extreme("cpu_some10", max)],
        ["Most steal time (%)", extreme("host_steal_pct", max)],
        ["Most QEMU resident memory (MiB)", extreme("qemu_rss_mib", max)],
        ["Most share of one processor of a single QEMU vCPU",
         max((v for r in records for v in (r.get("qemu_vcpu_share") or {}).values() if isinstance(v, (int, float))),
             default=None)],
        ["Least free on the work disk, on / (GiB)", f"{extreme('free_work_gib', min)}, {extreme('free_root_gib', min)}"],
        ["Kernel lines that name a cause", alarms[-5:] or "none"],
        ["Heartbeat to GitHub (last sample)", records[-1].get("api")],
    ])
    return lines


def write(out: pathlib.Path) -> None:
    results = json.loads((out / "results.json").read_text())
    meta, scenarios, sessions = results["meta"], results["scenarios"], results["sessions"]
    phases = results.get("phases", {})
    lines = ["# dualrun: results of this run", "",
             "Both configurations are QEMU/KVM virtual machines on a CI runner (nested virtualisation). "
             "\"Native\" means the stand-in PC configuration, not a real computer.", ""]
    media = meta.get("media", {})
    lines += table(["Item", "Value"], [
        ["Run", f"{meta.get('run')} at commit {str(meta.get('commit'))[:10]}, dispatched by {meta.get('dispatched_by')}"],
        ["Started, finished (UTC)", f"{meta.get('started_utc')}, {meta.get('finished_utc')}"],
        ["Medium", f"{media.get('name')} ({media.get('bytes')} bytes, SHA-256 {media.get('sha256')})"],
        ["Host", f"{meta.get('cpu')}, {meta.get('host_cpus')} processors, {meta.get('host_memory_mb')} MiB, kernel {meta.get('kernel')}"],
        ["QEMU", f"{meta.get('qemu')}; devices: {meta.get('qemu_has')}"],
        ["Device-mapper targets", ", ".join(meta.get("dm_targets", []))],
        ["Firmware", meta.get("firmware")],
    ])

    lines += host_section(meta, out)

    if phases:
        lines += ["## Phases (one workflow step each)", ""]
        lines += table(["Phase", "Status", "Minutes", "Limit (min)", "Budget left at start (min)",
                        "Windows starts after", "Left by an earlier step",
                        "Progress reports to GitHub (not the phase's result)"],
                       [[name, phase_status(p), p.get("minutes"), p.get("limit_minutes"), p.get("budget_minutes_left"),
                         p.get("windows_ok_after"), bool(p.get("left_by_an_earlier_step")),
                         progress_reports(p)] for name, p in phases.items()])
        rows = [[name, part.get("name"), bool(part.get("asked", True)), part.get("result"), part.get("why"),
                 part.get("seconds"), ", ".join(part.get("evidence") or [])]
                for name, p in phases.items() for part in p.get("parts") or []]
        lines += ["## The parts of every phase", "",
                  "done: asked, and it happened. failed: Windows did not do it within the deadline with the harness "
                  "working (a measurement). not done: the harness could not ask or could not observe (the run is red).", ""]
        lines += table(["Phase", "Part", "Asked", "Result", "Why", "Seconds", "Evidence"], rows)
    if (out / "matrix.md").exists():
        lines += ["#" + line if line.startswith("#") else line for line in (out / "matrix.md").read_text().splitlines()] + [""]
    if (out / "clock.md").exists():
        lines += ["#" + line if line.startswith("#") else line for line in (out / "clock.md").read_text().splitlines()] + [""]
    lines += monitor_digest(out)

    install = scenarios.get("install", {})
    lines += ["## Installation", ""]
    lines += table(["Item", "Value"], [[k, v] for k, v in install.items() if k not in ("images_on_medium",)])

    lines += ["## Every start", ""]
    rows = []
    for s in sessions:
        facts = s.get("facts") or {}
        product = facts.get("product") or {}
        rows.append([
            s.get("tag"), s.get("kind"), s.get("mode", ""), s.get("identity", ""), s.get("tpm", ""),
            (f"{s.get('hyperv_asked')}: {len(s['hyperv'])} flags" if isinstance(s.get("hyperv"), list)
             else s.get("hyperv_asked", "")),
            s.get("start_to_agent_s") if s.get("start_to_agent_s") is not None or not (s.get("no_agent") or {}).get("state")
            else f"none: {s['no_agent']['state']}", s.get("end"), s.get("end_seconds"),
            "forced" if s.get("forced_off") else "",
            (s.get("attach") or {}).get("refusals") or "",
            product.get("name"), product.get("uuid"), facts.get("licence_status"), facts.get("grace_minutes"),
            f"{facts.get('devices_present')}/{facts.get('devices_known')}" if facts else None,
            len(facts.get("devices_with_problems") or []) if facts else None,
            device_change(facts),
            early(s),
            loaded(s),
            s.get("tur_partition_unchanged"),
            (s.get("detach") or {}).get("partition_table", {}) and (s["detach"]["partition_table"] or {}).get("guest_changed_its_copy"),
            outside_writes(s),
            (s.get("previous_end") or {}).get("verdict") or (s.get("previous_end") or {}).get("error"),
            ("restarted, asked again" if s.get("restarted_instead") else "")
            + (f"; guest restarted itself x{len(s['guest_restarted_itself'])}" if s.get("guest_restarted_itself") else "")
            + ("; locked: asked again with /f" if s.get("locked_at_end") else "")
            + ("; power button not obeyed" if s.get("power_button_not_obeyed_after_s") else "")
            + ("; power button after the request" if s.get("power_button_after_request") else ""),
            end_steps(s),
            changes(s.get("boot_state_after")),
            priority(s),
        ])
    lines += table(["Start", "Kind", "Mode", "Identity", "TPM", "Enlightenments (asked: ran)", "Start to agent (s)", "Ended by", "End (s)", "Forced",
                    "Refusals", "Model reported", "UUID reported", "Licence status", "Grace (min)",
                    "Devices present/known", "Devices with problems", "Known devices +added/-gone",
                    "Early screens (samples, repair)", "Firmware loaded (its own line, first early sample)",
                    "TUR's partition unchanged", "Partition table written by guest",
                    "Writes outside Windows' partitions", "How the start before ended (Windows' record)",
                    "End anomalies", "End requests (time, answer)", "Boot state changed by this start",
                    "QEMU nice (process), oom score"], rows)

    trips = [(name, scenarios[name]) for name in scenarios if name.startswith("trip-")]
    if trips:
        lines += ["## Round trips (H1)", ""]
        rows = []
        for name, trip in trips:
            if "not_run" in trip:
                rows.append([name, f"NOT RUN: {trip['not_run']}"] + [""] * 9)
                continue
            guest, native, h1 = trip.get("guest") or {}, trip.get("native") or {}, trip.get("h1") or {}
            rows.append([name, f"{trip.get('identity')}, TPM {trip.get('tpm')}, {trip.get('hyperv_asked')}",
                         ("via a committed layer; " if trip.get("via_layer") else "") + str(trip.get("guest_closed_by")),
                         guest.get("start_to_agent_s"), guest.get("end_seconds"),
                         outside_writes(guest) if guest else None,
                         ((trip.get("check_after_guest") or {}).get("check") or {}).get("refusals"),
                         native.get("start_to_agent_s"), native.get("end_seconds"),
                         native.get("boot_drivers_same_as_baseline"),
                         ("KILL MET" if h1.get("kill_criterion_met") else "no") + (f"; {trip['stops_the_later_trips']}"
                                                                                  if trip.get("stops_the_later_trips") else "")])
        lines += table(["Trip", "Identity, TPM, enlightenments", "Guest closed by", "Guest to agent (s)", "Guest end (s)",
                        "Writes outside Windows' partitions", "Check-list after the guest", "Native to agent (s)",
                        "Native end (s)", "Boot drivers as the baseline", "H1 kill criterion"], rows)

    passes = [(name, scenarios[name]) for name in ("states", "states-a", "states-b") if name in scenarios]
    if passes:
        lines += ["## `states`, per pass (report 5.22: TUR's entry first in states-a, Windows' first in states-b)", ""]
        rows = []
        for name, record in passes:
            if "not_run" in record:
                rows.append([name, f"NOT RUN: {record['not_run']}"] + [""] * 9)
                continue
            fast = next((e for e in record.get("ends") or [] if str(e.get("start")).startswith("state-fast")
                         and "anyway" not in str(e.get("start"))), {})
            rows.append([name, record.get("entry_first_in_the_pcs_boot_order"),
                         f"{fast.get('end')}, {fast.get('end_seconds')} s" + (", FORCED OFF" if fast.get("forced_off") else "")
                         if fast else NOT_TESTED,
                         record.get("fast_startup_left_on_disk", NOT_TESTED),
                         refusal_cell(record, "fast_startup_refused", "fast_startup_left_on_disk"),
                         refusal_cell(record, "hibernation_refused", "hibernation_left_on_disk"),
                         button_cell(record), resume_cell(record), locked_cell(record),
                         record.get("forced_off"), record.get("ends_clean")])
        lines += table(["Pass", "First in the PC's BootOrder", "Fast Startup shutdown (end, s)",
                        "Left on disk", "Fast Startup refused", "Hibernation refused",
                        "Fast Startup session saved by the power button", "Resume to agent (s)",
                        "Shutdown after resume answered 1271", "Forced off", "Ends clean"], rows)

    store_rows = guest_store_rows(sessions)
    if store_rows:
        lines += ["## The guest's store, per guest start (report 5.19, arm A)", "",
                  "Built before every guest session as a mirror of the stand-in PC's store, BootNext = Windows' entry, "
                  "and kept through restarts inside the session; after the session compared with that mirror (variables added, removed, changed by Windows or "
                  "the firmware). The decoded entries are in results.json (guest_store.after_session).", ""]
        lines += table(["Start", "Built as", "Mirror (SHA-256)", "BootNext (Windows' entry)",
                        "Firmware loaded (last start)", "BootNext gone after", "Added", "Removed", "Changed",
                        "Boot entries", "Restarts inside the guest (BootNext before re-arming)"], store_rows)

    boot_state = results.get("boot_state") or []
    if boot_state:
        lines += ["## Boot state after each start (EFI system partition, both firmware variable stores)", "",
                  "Each row is compared with the row before it, so every change belongs to exactly one start. "
                  "The manifests are in boot-state/ (one small file each), not here.", "",
                  "\"What changed\" names a firmware variable only when it is one of UEFI's global ones (the boot "
                  "entries, their order, consoles, language): that is Windows or the firmware rewriting the boot "
                  "settings. Variables under any other vendor's GUID are in the column after it. The firmware's own "
                  "counter (MTC) moved in every native start of run 48697718409; by itself it says nothing about "
                  "Windows.", ""]
        lines += table(["After", "Compared with", "Files on the partition", "BCD objects", "What changed",
                        "Firmware variables that are not boot variables",
                        "TUR's entry in the PC's BootOrder"],
                       [[e.get("after"), e.get("since"), e.get("esp_files"), e.get("bcd_objects"), changes(e),
                         other_variables(e), tur_entry(e)] for e in boot_state])

    records = (scenarios.get("final") or {}).get("boot_records_by_start")
    if records:
        lines += ["## Windows' own boot records (H10)", ""]
        lines += table(["Start", "Windows started (UTC)", "Boot record (ms)", "Why none"],
                       [[r.get("start"), r.get("boot_utc"), r.get("boot_ms"), r.get("none")] for r in records])

    lines += ["## Volumes as Windows lists them", ""]
    rows = []
    for s in sessions:
        facts = s.get("facts") or {}
        if not facts.get("partitions"):
            continue
        letters = ", ".join(f"{p.get('number')}:{p.get('letter') or '-'}({p.get('type')})"
                            for p in sorted(facts["partitions"], key=lambda p: (p.get("disk", 0), p.get("number", 0))))
        labels = ", ".join(f"{v.get('letter') or '-'}:'{v.get('label')}'/{v.get('fs')}" for v in facts.get("volumes", [])
                           if v.get("type") == "Fixed")
        disks = ", ".join(f"{d.get('name')} [{d.get('bus')}] serial {d.get('serial')}" for d in facts.get("disks", []))
        rows.append([s.get("tag"), letters, labels, disks])
    lines += table(["Start", "Partitions: number:letter(type)", "Fixed volumes: letter:'label'/filesystem", "Disks"], rows)

    for name, record in scenarios.items():
        if name == "install":
            continue
        lines += [f"## Scenario `{name}`", ""]
        if "not_run" in record:
            lines += [f"**NOT RUN:** {record['not_run']}", ""]
            continue
        lines += ["```json", json.dumps(record, indent=1, default=str)[:60000], "```", ""]
    (out / "results.md").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    write(pathlib.Path(sys.argv[1]))
