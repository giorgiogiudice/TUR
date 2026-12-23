#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The workflow's last step: did every selected phase do its work?

    python3 -I outcome.py --results OUT/results.json --selected install,native0,... [--summary FILE]

Prints every selected phase that is missing from results.json or whose status is not "ran" (its
reason included), every PART a phase was asked to do and did not (ci/parts.py: anything but "done" or
"failed"), and a table of all parts; writes the same lines to FILE (the job summary), and exits 1 if
there is any such phase or part. Exits 0 when everything asked was done, whatever it found: a negative
finding ("failed": Windows did not do it, with the harness working) is a result; "not done" is not.

Why: run 48697718409 ended green although three of its eight selected phases had measured
nothing, and run 51222898415 although one phase had done half of its work. This runs after the last upload, so a red run has lost no evidence. A results.json that
is missing or cannot be read is reported, not a crash: nothing can then be said of any phase.

Standard library only, no import from this directory: it runs with `python3 -I`.
"""

from __future__ import annotations

import argparse
import json
import sys

LONGEST = 600          # of one line: a reason can quote a launcher's error


def line_of(text: object) -> str:
    return " ".join(str(text).split())[:LONGEST]


def parts_of(record: dict) -> list[dict]:
    parts = record.get("parts")
    return [p for p in parts if isinstance(p, dict)] if isinstance(parts, list) else []


def undone(record: dict) -> list[dict]:
    """The parts asked for that are neither done nor failed. The rule of ci/parts.py, repeated: no import here."""
    return [p for p in parts_of(record) if p.get("asked", True) and p.get("result") not in ("done", "failed")]


def table(results: object, selected: list[str]) -> list[str]:
    """Every part of the selected phases, as a Markdown table."""
    phases = results.get("phases") if isinstance(results, dict) else None
    lines = ["| Phase | Part | Asked | Result | Seconds |", "|---|---|---|---|---|"]
    for name in selected:
        record = phases.get(name) if isinstance(phases, dict) else None
        for part in parts_of(record) if isinstance(record, dict) else []:
            said = str(part.get("result")) + (f": {part['why']}" if part.get("why") else "")
            cells = [name, part.get("name"), "yes" if part.get("asked", True) else "no", line_of(said)[:240],
                     "-" if part.get("seconds") is None else part["seconds"]]
            lines.append("| " + " | ".join(line_of(c).replace("|", "\\|") for c in cells) + " |")
    return lines if len(lines) > 2 else []


def problems(results: object, selected: list[str]) -> list[str]:
    """One line per selected phase that did not do its work, and per part of it that was not done."""
    phases = results.get("phases") if isinstance(results, dict) else None
    if not isinstance(phases, dict):
        return ["results.json holds no record of any phase"]
    found = []
    for name in selected:
        record = phases.get(name)
        if not isinstance(record, dict):
            found.append(f"{name}: missing (its step did not start, or was stopped before it recorded anything)")
            continue
        status = record.get("status")
        missing = [line_of(f"{name}, part {p.get('name')}: {p.get('result') or 'no result'}") for p in undone(record)]
        if status == "ran":
            found += missing                # a phase that says "ran" with a part undone is caught here all the same
            continue
        if not status:
            status = "no status (its step was stopped before the phase ended)"
        reason = record.get("reason") or record.get("harness_error")
        found.append(line_of(f"{name}: {status}" + (f": {reason}" if reason else "")))
        if len(parts_of(record)) > 1:
            found += missing                # (a phase of one part would only say the same again)
    return found


def report(path: str, selected: list[str]) -> tuple[list[str], int]:
    """The lines to print, and the exit code."""
    if not selected:
        return ["The selection of phases was not recorded: the run stopped before it chose them."], 1
    try:
        with open(path, encoding="utf-8") as handle:
            results = json.load(handle)
    except (OSError, ValueError) as error:
        return [line_of(f"results.json could not be read ({type(error).__name__}: {error}): nothing is known of the "
                        f"selected phases {', '.join(selected)}")], 1
    found = problems(results, selected)
    parts = table(results, selected)
    parts = ["", *parts] if parts else []
    if not found:
        return [f"Every selected phase ran, and every part asked for was done: {', '.join(selected)}.", *parts], 0
    return [f"{len(found)} problem(s) with the {len(selected)} selected phases:", *[f"- {line}" for line in found], *parts], 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--results", required=True)
    parser.add_argument("--selected", required=True, help="the phases, separated by commas ($PHASES_SELECTED)")
    parser.add_argument("--summary", default="", help="a file the lines are added to ($GITHUB_STEP_SUMMARY)")
    args = parser.parse_args(argv)
    lines, code = report(args.results, [name.strip() for name in args.selected.split(",") if name.strip()])
    text = "\n".join(lines) + "\n"
    print(text, end="", flush=True)
    if args.summary:
        try:
            with open(args.summary, "a", encoding="utf-8") as handle:
                handle.write("\n## Did every selected phase run?\n\n" + text)
        except OSError as error:
            print(f"the job summary was not written: {error}")
    return code


if __name__ == "__main__":
    sys.exit(main())
