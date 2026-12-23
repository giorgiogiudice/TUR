#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The workflow's last step: did every selected phase do its work?

    python3 -I outcome.py --results OUT/results.json --selected install,native0,... [--summary FILE]

Prints every selected phase that is missing from results.json or whose status is not "ran" (its
reason included), writes the same lines to FILE (the job summary), and exits 1 if there is any.
Exits 0 when every selected phase ran, whatever the phases found: a negative finding is a result,
a phase that did not run is not.

Why: run 48697718409 ended green although three of its eight selected phases had measured
nothing. This runs after the last upload, so a red run has lost no evidence. A results.json that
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


def problems(results: object, selected: list[str]) -> list[str]:
    """One line per selected phase that did not do its work."""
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
        if status == "ran":
            continue
        if not status:
            status = "no status (its step was stopped before the phase ended)"
        reason = record.get("reason") or record.get("harness_error")
        found.append(line_of(f"{name}: {status}" + (f": {reason}" if reason else "")))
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
    if not found:
        return [f"Every selected phase ran: {', '.join(selected)}."], 0
    return [f"{len(found)} problem(s) with the {len(selected)} selected phases:"] + [f"- {line}" for line in found], 1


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
