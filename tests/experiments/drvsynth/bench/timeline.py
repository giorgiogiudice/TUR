# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The readable form (.timeline.md) of a session's timeline (.timeline.json),
written by bench/sessions.py and again by bench/timeline_noise.py.

A timeline is {"session", "title", "capture", "text", "clock", "entries"};
an entry is an action {"from", "to", "did", "shown", ["picture"]} or a
thing that happened during one {"at", "did"}. A timeline made imprecise has
"approximate": true and its times are whole seconds.
"""

from __future__ import annotations


def markdown(doc: dict, packets: int, header: list[str]) -> str:
    stem = doc["capture"].rsplit(".", 1)[0]
    approximate = doc.get("approximate", False)
    fmt = (lambda t: f"{t:.0f}") if approximate else (lambda t: f"{t:.3f}")
    md = [*header, f"# Session {doc['session']:02d}: {doc['title']}", "",
          f"Capture: `{stem}.pcapng` (readable form: `{stem}.txt`), {packets} USB events.",
          ("Times are approximate: seconds since the capture started, rounded, and not everything that "
           "happened in the room was noted." if approximate else
           "Times are seconds since the capture started, on the same clock as the capture."),
          "Each \"did\" entry is one run of the gadget's Windows program; \"saw\" is what it printed.",
          "Entries with a single time are things that happened while the program was running.", ""]
    for e in doc["entries"]:
        if "at" in e:
            md.append(f"- **{fmt(e['at'])} s**: {e['did']}")
            continue
        md.append(f"- **{fmt(e['from'])} - {fmt(e['to'])} s**: did: {e['did']}")
        if e.get("picture"):
            md.append("  - the picture (16 x 8 pixels; `.` is off, `1`-`f` are brightness levels, `f` brightest):")
            md.append("")
            md.append("    ```text")
            md += [f"    {row}" for row in e["picture"]]
            md.append("    ```")
            md.append("")
        if e.get("shown"):
            md.append("  - saw:")
            md.append("")
            md.append("    ```text")
            md += [f"    {line}" for line in e["shown"]]
            md.append("    ```")
            md.append("")
        elif "shown" in e:
            md.append("  - saw: nothing (no output)")
    return "\n".join(md) + "\n"
