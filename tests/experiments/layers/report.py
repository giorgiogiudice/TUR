#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Tables from the layers experiment's JSON, as Markdown on standard output.

    report.py EVIDENCE_DIR

Reads results.json and fsmatrix*.json there (and under vm/ when that is the
evidence of the virtual machine), and from the virtual machine selinux.json
(kmsg.py) and logs/*/mount-release.jsonl (layerlib.Store.await_release).
Prints what is there; a missing part is "NOT RUN", never a guess.
"""

from __future__ import annotations

import json
import pathlib
import statistics
import sys

STAGES = ("install", "launch", "check", "uninstall")


def load(path: pathlib.Path):
    try:
        return json.loads(path.read_text())
    except (OSError, json.JSONDecodeError):
        return None


def mb(value) -> str:
    return "n/a" if value is None else f"{value / 1e6:.1f} MB"


def seconds(value) -> str:
    return "n/a" if value is None else f"{value:.2f} s"


def table(header: list[str], rows: list[list]) -> list[str]:
    lines = ["| " + " | ".join(header) + " |", "|" + "---|" * len(header)]
    for row in rows:
        lines.append("| " + " | ".join(str(cell).replace("|", "\\|").replace("\n", " ") for cell in row) + " |")
    return lines + [""]


def cell(app: dict, name: str) -> str:
    entry = app.get(name, {})
    status = entry.get("status", "not-run")
    if status == "not-run":
        return "not run"
    if name == "install" and "seconds" in entry:
        return f"{status} ({entry['seconds']:.1f} s)"
    if name == "launch" and "seconds_to_window" in entry:
        return f"{status} (window {entry['seconds_to_window']:.1f} s)"
    if name == "check" and "seconds" in entry:
        return f"{status} ({entry['seconds']:.1f} s)"
    return status


def passes(results: dict) -> list[str]:
    lines: list[str] = []
    for key in sorted(results):
        if not key.startswith("pass:"):
            continue
        data = results[key]
        lines += [f"#### Pass `{key[5:]}`: {data.get('kind')} prefixes, {data.get('wine')}"
                  + (f", base `{data['base']}`" if data.get("base") else ""), ""]
        rows = []
        for app in data.get("apps", []):
            notes = "; ".join(f"{name}: {app[name].get('detail')}" for name in STAGES
                              if app.get(name, {}).get("status") in ("fail", "partial") and app[name].get("detail"))
            if app.get("harness_error"):
                notes += f" harness error: {app['harness_error']}"
            rows.append([app.get("prefix"), *(cell(app, name) for name in STAGES),
                         mb(app.get("disk", {}).get("apparent_bytes")), notes[:500]])
        lines += table(["Prefix", "Install", "Launch", "Check", "Uninstall", "Own bytes", "Notes"], rows)
    return lines


def matrix(report: dict | None, title: str) -> list[str]:
    if not report:
        return [f"### {title}", "", "NOT RUN", ""]
    lines = [f"### {title}", "", f"Kernel `{report.get('kernel')}`, {report.get('bubblewrap')}, "
             f"{report.get('mount_version')}. overlay module defaults: "
             + ", ".join(f"{key.rsplit('/', 1)[1]}={value}" for key, value in report.items()
                         if key.startswith("/sys/module/overlay")), ""]
    rows = []
    for case in report.get("cases", []):
        if "status" in case:
            rows.append([case["case"], case["status"], "", "", "", ""])
            continue
        mount = case.get("mount", {})
        ops = case.get("ops", {})
        failed = [f"{name} ({entry.get('error')})" for name, entry in ops.items() if not entry.get("ok")]
        case_ops = {name: entry.get("value") for name, entry in ops.items() if name.startswith("case:")}
        rows.append([case["case"],
                     "mounted" if mount.get("ok") else f"refused: {mount.get('stderr', '')[:120]}",
                     "ok: " + case["bubblewrap"].get("stdout", "").replace("\n", " ")[-40:]
                     if case.get("bubblewrap", {}).get("ok")
                     else "failed: " + case.get("bubblewrap", {}).get("stderr", "")[:120],
                     "; ".join(failed) or ("none" if mount.get("ok") else ""),
                     "; ".join(f"{name[6:]}: {value}" for name, value in case_ops.items())[:400],
                     " / ".join(case.get("kernel_messages", [])[-2:])[:300]])
    lines += table(["Arrangement", "Mount in a user namespace", "bubblewrap --overlay", "Operations that failed",
                    "Case", "Kernel said"], rows)
    timing = []
    for case in report.get("cases", []):
        ops = case.get("ops", {})
        if not ops:
            continue

        def value(name: str):
            entry = ops.get(name, {})
            return entry.get("value", entry.get("error", "n/a")) if entry else "n/a"

        def took(name: str):
            entry = ops.get(name, {})
            return f"{entry['seconds'] * 1000:.0f} ms" if entry.get("ok") else entry.get("error", "n/a")
        timing.append([case["case"], took("chmod of a 64 MiB lower file (copy up)"),
                       took("opening a 64 MiB lower file for writing, writing nothing (copy up)"),
                       value("stat of 2000 lower files through the overlay, first pass (microseconds each)"),
                       value("the same, second pass"), value("the same files on the lower layer itself"),
                       value("2000 names that are not there, through the overlay (microseconds each)"),
                       "allowed" if case.get("second_mount_of_same_upper", {}).get("ok") else "refused"])
    lines += table(["Arrangement", "Copy up 64 MiB (chmod)", "Copy up 64 MiB (open for writing)",
                    "stat via overlay, first (µs)", "second (µs)", "on the lower layer (µs)", "missing name (µs)",
                    "Second mount of the same upper"], timing)
    return lines


def h1(results: dict) -> list[str]:
    data = results.get("h1")
    if not data:
        return ["### H1: prefix against layer", "", "NOT RUN", ""]
    lines = ["### H1: prefix against layer", "", f"{data.get('wine')}.", ""]
    rows, startup = [], []
    for name, entry in data.get("variants", {}).items():
        if "status" in entry:
            rows.append([name, entry["status"]] + [""] * 8)
            continue
        first, second, base = entry.get("plain_first", {}), entry.get("plain_second", {}), entry.get("base", {})
        layers = entry.get("layers", [])
        run = entry.get("layer_first_run", {})
        rows.append([
            name + (" (drive C: case-folded)" if entry.get("casefold") else ""),
            f"{seconds(first.get('seconds'))}, {seconds(second.get('seconds'))}",
            mb(second.get("disk", {}).get("apparent_bytes")),
            mb(base.get("disk", {}).get("apparent_bytes")),
            (f"{min(layer['seconds'] for layer in layers) * 1000:.1f} to "
             f"{max(layer['seconds'] for layer in layers) * 1000:.1f} ms") if layers else "n/a",
            f"{layers[0]['bytes']} B ({layers[0]['allocated']} allocated)" if layers else "n/a",
            f"exit {run.get('exit')}, {seconds(run.get('seconds'))}" if run else "n/a",
            mb(run.get("disk", {}).get("apparent_bytes")) if run else "n/a",
            f"{seconds(entry.get('copy_plain', {}).get('seconds'))}, "
            f"{mb(entry.get('copy_plain', {}).get('disk', {}).get('allocated_bytes'))} allocated",
            entry.get("verify_base", {}).get("unchanged", "n/a"),
            entry.get("harness_error", "")])
        samples = entry.get("startup", {})
        line = [name]
        for kind in ("plain", "layer"):
            for field in ("program_seconds", "seconds"):
                values = [sample[field] for sample in samples.get(kind, [])
                          if sample.get("exit") == 0 and sample.get(field) is not None]
                line.append(f"{statistics.median(values):.2f} ({min(values):.2f} to {max(values):.2f}), n={len(values)}"
                            if values else "n/a")
        startup.append(line)
    lines += table(["File system", "Plain prefix: create (two)", "Plain prefix bytes", "Base bytes",
                    "Layer: create (five)", "Layer bytes", "Wine's first start in a layer",
                    "Layer bytes after it", "Copy of a plain prefix", "Base unchanged", "Error"], rows)
    lines += ["`wine cmd /c exit`, alternating plain and layered, seconds, median (range). \"Program\" is until "
              "the program returned; \"all\" includes the Wine server's exit.", ""]
    lines += table(["File system", "Plain: program", "Plain: all", "Layer: program", "Layer: all"], startup)
    return lines


def rebase(results: dict) -> list[str]:
    data = results.get("rebase")
    update = results.get("update", {})
    lines = ["### H3: registry rebase across a Wine version change", ""]
    if not data:
        return lines + ["NOT RUN", ""]
    lines += [f"Layers made under `{data.get('old_wine')}`, rebased and run under `{data.get('wine')}`.", ""]
    if update:
        rows = []
        for label, key in (("old to updated", "registry_old_to_updated"), ("old to fresh", "registry_old_to_fresh"),
                           ("updated to fresh", "registry_updated_to_fresh")):
            for name, size in update.get(key, {}).items():
                rows.append([label, name, size["keys_created"], size["keys_deleted"], size["keys_changed"],
                             size["values_set"], size["values_deleted"]])
        lines += table(["Bases", "File", "Keys created", "Keys deleted", "Keys changed", "Values set",
                        "Values deleted"], rows)
        rows = [[label, entry.get("exit"), seconds(entry.get("seconds")), extra]
                for label, entry, extra in (
                    ("the base (once per machine)", update.get("update_base", {}), ""),
                    ("a plain prefix with 7-Zip (today, per prefix)", update.get("update_plain", {}),
                     f"{mb(update.get('update_plain', {}).get('bytes_before'))} to "
                     f"{mb(update.get('update_plain', {}).get('bytes_after'))}"),
                    ("a layer over the old base (naive)", update.get("update_layer_naively", {}),
                     f"layer {mb(update.get('update_layer_naively', {}).get('bytes_before'))} to "
                     f"{mb(update.get('update_layer_naively', {}).get('bytes_after'))}")) if entry]
        lines += table(["`wineboot --update` of", "Exit", "Time", "Bytes"], rows)
        for label, key in (("old to updated", "files_old_to_updated"), ("old to fresh", "files_old_to_fresh")):
            if key in update:
                lines += [f"Files, {label}: {update[key]}", ""]
    for target, entry in data.get("targets", {}).items():
        lines += [f"#### Onto the `{target}` base", ""]
        if "apps" not in entry:
            lines += [str(entry.get("status")), ""]
            continue
        lines += [f"Noise pairs left to the base: {entry.get('noise_pairs')}", ""]
        rows = []
        for app, found in entry["apps"].items():
            if "delta" not in found:
                rows.append([app, found.get("status")] + [""] * 7)
                continue
            system = found["delta"].get("system.reg", {})
            user = found["delta"].get("user.reg", {})
            status = next((item for item in entry.get("pass", []) if item["id"] == app), {})
            rows.append([app,
                         f"{system.get('keys_created', 0)}+{user.get('keys_created', 0)} keys, "
                         f"{system.get('values_set', 0)}+{user.get('values_set', 0)} values",
                         "; ".join(f"{name}: {info['applied']} applied, {info['noise_skipped']} noise"
                                   for name, info in found.get("registry_files", {}).items()),
                         found.get("conflicts"),
                         f"{found.get('stale_files_dropped')} ({mb(found.get('stale_bytes'))})",
                         f"{len(found.get('kept_modified', [])) + len(found.get('both_changed', []))}"
                         f" (+{len(found.get('hides_new_base_file', []))} hiding a new base file)",
                         seconds(found.get("rebase_seconds")),
                         f"{status.get('launch', 'n/a')} / {status.get('check', 'n/a')}",
                         "; ".join(found.get("registry_complaints", []))[:200] or "none"])
        lines += table(["Application", "Its changes (system+user)", "Replayed", "Conflicts", "Stale files dropped",
                        "Base files it changed", "Rebase time", "Launch / check after", "Wine's complaints"], rows)
        for app, found in entry["apps"].items():
            for conflict in found.get("conflict_list", [])[:12]:
                lines.append(f"- `{app}` {conflict['file']} {conflict['kind']}: `{conflict['key']}` "
                             f"`{conflict.get('value')}`: mine `{conflict.get('mine')}`, base `{conflict.get('base')}`")
        lines += ["", f"Base after: {entry.get('verify_base')}", ""]
    return lines


def rest(results: dict) -> list[str]:
    lines: list[str] = []
    for name, title in (("preflight", "Preflight"), ("disk", "Ten applications: disk"),
                        ("groups", "H4: groups"), ("safety", "H5: safety"), ("extras", "Extras"),
                        ("remove-layered", "Removal"), ("mini", "Applications on layers, per file system")):
        data = results.get(name)
        lines += [f"### {title}", ""]
        if data is None:
            lines += ["NOT RUN", ""]
            continue
        text = json.dumps(data, indent=1, default=str)
        if len(text) > 12000:
            text = text[:12000] + "\n... (cut; the whole is in results.json)"
        lines += ["```json", text, "```", ""]
    old = results.get("old-base")
    if old:
        lines += ["### The old base", "", "```json",
                  json.dumps({key: old.get(key) for key in ("wine", "roundtrip", "verify_base", "phase_error")},
                             indent=1, default=str),
                  json.dumps({"base": {key: old.get("base", {}).get(key) for key in
                                       ("create_seconds", "wineboot_seconds", "disk", "registry_bytes",
                                        "profile_links", "casefolded")},
                              "noise": {key: old.get("noise", {}).get(key) for key in ("captured", "disk", "runs")}},
                             indent=1, default=str)[:6000], "```", ""]
    errors = {name: data.get("phase_error") for name, data in results.items()
              if isinstance(data, dict) and data.get("phase_error")}
    lines += ["### Phases that ended with a harness error", "", str(errors or "none"), ""]
    return lines


def selinux(directory: pathlib.Path) -> list[str]:
    data = load(directory / "selinux.json")
    lines = ["### SELinux", ""]
    if data is None:
        asked = directory / "selinux-asked.txt"
        return lines + [("**SELinux: not known: the virtual machine wrote no selinux.json.** "
                         + (asked.read_text().strip() if asked.is_file() else "")
                         + " See selinux-setup.txt, selinux.txt, vm-inner.txt and qemu-console.txt.").strip(), ""]
    lines += [f"**{data.get('line')}**", ""]
    probes = data.get("probes", [])
    lines += [f"- getenforce at the start: {data.get('start_mode') or 'n/a'}; at the end: "
              f"{data.get('end_mode') or 'n/a'}; switches in the log: "
              + (", ".join(f"{change['old']}→{change['enforcing']} at {change['seconds']:.1f} s"
                           for change in data.get("enforcing_changes", [])) or "none"),
              f"- Denials while enforcing, apart from the probe: {data.get('denials_while_enforcing')} "
              f"({data.get('distinct_denials_while_enforcing')} distinct). Before enforcing (loading the policy "
              f"and relabelling, permissive): {data.get('denials_before_enforcing')}.",
              f"- The probe (mprotect of the heap with PROT_EXEC, as the user): "
              + "; ".join(f"{item.get('file')}: {item.get('mprotect', item.get('error'))}, as "
                          f"{item.get('context')}, on the heap: {item.get('on_initial_heap')}" for item in probes)
              + f". Its denials found in the log: {data.get('probe_denials_logged')} of {len(probes)}.",
              f"- Lost log records: {len(data.get('logging_losses', []))}"
              + (": " + " / ".join(data["logging_losses"][:5]) if data.get("logging_losses") else ""), ""]
    if data.get("state") == "enforcing" and not data.get("denials_while_enforcing"):
        if probes and data.get("probe_denials_logged", 0) >= len(probes):
            lines += ["No denial other than the probe's was logged while enforcing, and the probe's denial was "
                      "found every time it was made: the log worked. Denials the policy marks `dontaudit` are "
                      "never logged.", ""]
        else:
            lines += ["No denial other than the probe's was logged while enforcing, but the probe's denial was "
                      "not found every time: **the absence of denials is not proven.**", ""]
    rows = [[row["count"], row["window"], row["verdict"], row["permissions"], row["comm"], row["name"],
             row["scontext"], row["tcontext"], row["tclass"], row["permissive"]]
            for row in data.get("avc", []) if row["window"] != "before enforcing"][:80]
    if rows:
        lines += table(["Count", "When", "Verdict", "Permissions", "Command", "Name", "Source context",
                        "Target context", "Class", "Permissive"], rows)
    text = directory / "selinux.txt"
    if text.is_file():
        lines += ["```text", text.read_text(errors="replace").strip()[:6000], "```", ""]
    return lines


def releases(directory: pathlib.Path) -> list[str]:
    """One sandbox per layer: was the previous sandbox on a layer still there
    when the next was due, and how long did it take to go?"""
    lines = ["### One sandbox per layer: is the previous one gone?", ""]
    entries = []
    for path in sorted((directory / "logs").glob("*/mount-release.jsonl")):
        for line in path.read_text(errors="replace").splitlines():
            try:
                entries.append({"store": path.parent.name, **json.loads(line)})
            except json.JSONDecodeError:
                continue
    if not entries:
        return lines + ["NOT RUN: no mount-release.jsonl", ""]
    after = [entry for entry in entries if entry.get("when") == "after-end"]
    before = [entry for entry in entries if entry.get("when") == "before-start"]
    held = [entry for entry in after if entry.get("holders")]
    waited = [entry for entry in before if entry.get("holders")]
    released = [entry["released_after"] for entry in held if entry.get("released_after") is not None]
    unreadable = max((entry.get("namespaces_unreadable") or 0 for entry in entries), default=0)
    attributed = sum(entry.get("in_use_warnings") or 0 for entry in after)
    unattributed = sum(entry.get("in_use_warnings_before") or 0 for entry in before)
    lines += [f"- Sandboxes on a layer that had ended (bubblewrap had returned): {len(after)}; still held by a "
              f"process afterwards: {len(held)}"
              + (f", gone after {min(released):.3f} to {max(released):.3f} s (median "
                 f"{statistics.median(released):.3f} s)" if released else "")
              + f"; not gone within 30 s: {sum(1 for entry in held if entry.get('timed_out'))}.",
              f"- Sandboxes that had to wait before they started, because an earlier one on the same layer was "
              f"still there: {len(waited)} of {len(before)}"
              + (f" ({', '.join(entry['label'] for entry in waited[:12])})" if waited else "") + ".",
              f"- overlayfs \"in-use\" warnings the harness read from the kernel log right after a sandbox it "
              f"started: {attributed}; between sandboxes (an application's launch): {unattributed}"
              + ("" if any(entry.get("in_use_warnings") is not None for entry in after)
                 else " (the kernel log was not readable by the user: not counted)") + ".",
              f"- Mount namespaces of the user's own processes that could not be read: at most {unreadable} at "
              "a time (0 is needed for a look that found nothing to mean nothing was there).", ""]
    if held or waited:
        lines += table(["Store", "Label", "Layer", "When", "Holders", "Gone after", "In-use warnings"],
                       [[entry["store"], entry["label"], entry["layer"], entry["when"], entry["holders"],
                         entry.get("released_after"), entry.get("in_use_warnings", entry.get("in_use_warnings_before"))]
                        for entry in (held + waited)[:60]])
    data = load(directory / "selinux.json") or {}
    warnings = data.get("overlay_in_use_warnings", [])
    if warnings:
        starts = sorted((entry["monotonic"], entry) for entry in before if "monotonic" in entry)
        rows = []
        for warning in warnings:
            near = [entry for moment, entry in starts if moment <= warning["seconds"] + 1.0]
            entry = near[-1] if near else None
            rows.append([f"{warning['seconds']:.3f}", warning["text"][:60],
                         f"{entry['label']} on {entry['store']}/{entry['layer']} at {entry['monotonic']:.3f}"
                         if entry else "before the experiment's first sandbox (the file-system matrix)"])
        lines += ["Every overlayfs \"in-use\" warning in the kernel log, with the last sandbox start before it "
                  "(the kernel's clock and CLOCK_MONOTONIC are compared: an estimate, good to about a second):", ""]
        lines += table(["Kernel time (s)", "Warning", "Last sandbox start before it"], rows[:80])
    return lines


def main() -> int:
    evidence = pathlib.Path(sys.argv[1])
    out: list[str] = []
    for label, directory in (("Fedora containers on the runner's kernel", evidence),
                             ("Virtual machine on Fedora 45's kernel", evidence / "vm")):
        results = load(directory / "results.json")
        runner_matrix = load(directory / "fsmatrix-runner-kernel.json") or load(directory / "fsmatrix.json")
        if results is not None and set(results) <= {"download"}:
            results = None               # only the installers were fetched here
        not_run = directory / "not-run.txt"
        versions = directory / "vm-versions.txt"
        if results is None and runner_matrix is None and not not_run.is_file() and not versions.is_file():
            continue
        out += [f"## {label}", ""]
        if not_run.is_file():
            out += [not_run.read_text().strip(), ""]
        if versions.is_file():
            # The exact kernel (Fedora 45's of the day), QEMU and how the machine ended.
            out += ["```text", versions.read_text(errors="replace").strip()[:6000], "```", ""]
            out += selinux(directory)
        if results is None and runner_matrix is None:
            out += ["NOT RUN: the virtual machine left no results (see vm-inner.txt and qemu-console.txt).", ""]
            continue
        out += matrix(runner_matrix, "overlayfs without privilege, by file system and case folding")
        if versions.is_file():
            out += releases(directory)
        if results:
            out += h1(results) + passes(results) + rebase(results) + rest(results)
    print("\n".join(out) if out else "No results were written.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
