#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Score every candidate against the Windows judge.

    score.py --truth DIR [--truth-other DIR] --candidates DIR --out DIR

DIR/<candidate>/shapes.json is what run.py wrote. The judge is the `truth`
run on the newest Windows runner; `--truth-other` is the same corpus on an
older Windows, scored against the judge like any candidate: how far Windows
is from Windows is the ceiling for everything else, and it shows which
checks are too strict. `ps51` (Windows PowerShell 5.1 on the judge) is a
second such floor.

Verdicts:

    PASS        same exit class (or exact code where marked) and same shape
    PARTIAL     same exit class, at least half of the shape
    ANSWER      not the same, but TUR said so: an explanation or a refusal
                (the `tur-winshell:` marker on standard error)
    FAIL        anything else
    NOT RUN     the candidate did not start, or was stopped
    INVALID     the check does not hold on Windows itself; not counted:
                it fails on the judge (shape.truth_problem), or, with
                --truth-other, the other Windows does not pass it although
                both agree about the result (shape.judges_problem)
    NOT JUDGED  the two Windows judges disagree about the result itself (one
                could not find the program, their exit classes differ, or
                an exit-code-only check got different codes); not counted
                (shape.judges_problem; --rule judge-only turns both
                --truth-other rules off, the rule of run 48379107269)

Sets, each reported on its own: the main corpus (it alone decides the
verdict line under the hypothesis table), held-out set 1 (written on 14
November 2026; its results have been seen since), the main corpus and set 1
together (the combination of run 48379107269), and held-out set 2 (written
on 10 December 2026, unseen). The two held-out sets are never merged into
one figure. A set with no results in the artifacts is reported as not run.

Writes results.json, summary.md (the scorecard) and gaps.md.
"""

from __future__ import annotations

import argparse
import collections
import json
import pathlib
import re
import statistics
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import corpus  # noqa: E402
import shape  # noqa: E402

ORDER = ["windows-other", "ps51", "wine-cmd", "wine-pwsh", "pwsh-native", "pwsh-compat", "bash-shims", "router"]
LABEL = {
    "windows-other": "Windows, the other version (ceiling)",
    "ps51": "Windows PowerShell 5.1 on the judge (floor)",
    "wine-cmd": "(a) Wine cmd.exe and Wine's tools",
    "wine-pwsh": "(b) PowerShell 7 for Windows under Wine",
    "pwsh-native": "(c) PowerShell 7 for Linux, as shipped",
    "pwsh-compat": "(c+) PowerShell 7 for Linux + TurWinCompat",
    "bash-shims": "(e) pasted into bash, TUR names on PATH",
    "router": "(d) tur-winshell",
    "oracle": "best of (a), (b), (c), (c+) per command",
}
GROUPS = ["cmd", "tools", "ps"]
# The two held-out sets (corpus.py, `fresh`: True for set 1, 2 for set 2).
# They are reported each on its own and never merged into one held-out
# figure; the main corpus alone decides the verdict line it decides.
SET1 = "held-out set 1 (14 November; seen since)"
SET2 = "held-out set 2 (10 December; unseen)"
BOTH = "main corpus and held-out set 1 together"
NOT_FOUND = re.compile(r"Can't recognize|is not recognized as|command not found|CommandNotFoundException|"
                       r"No such file or directory")


def held_out_set(entry: dict) -> int:
    """0 for the main corpus, 1 or 2 for the held-out set the entry is in."""
    return int(entry["fresh"])


def load(path: pathlib.Path) -> dict:
    """A JSON file; also found one level up, where an artifact with a single
    candidate in it loses the candidate's directory."""
    for candidate in (path, path.parent.parent / path.name):
        try:
            return json.loads(candidate.read_text())
        except (OSError, ValueError):
            continue
    return {}


def classify(entries: list[dict], truth: dict, other: dict, rule: str) -> dict[str, tuple[str, str]]:
    """Which checks are not counted, and why: ident -> (kind, why), kind
    "invalid" or "not judged" (see the module's docstring)."""
    invalid: dict[str, tuple[str, str]] = {}
    for entry in entries:
        if not entry["truth"]:
            continue
        mine = truth.get(entry["id"])
        if mine is None:
            invalid[entry["id"]] = ("invalid", "not run on Windows")
        elif "notrun" in mine:
            invalid[entry["id"]] = ("invalid", mine["notrun"])
        else:
            problem = shape.truth_problem(entry, mine)
            if problem:
                invalid[entry["id"]] = ("invalid", problem)
            elif rule == "two-judges":
                found = shape.judges_problem(entry, mine, other.get(entry["id"]))
                if found:
                    invalid[entry["id"]] = found
    return invalid


def score_rows(entries: list[dict], invalid: dict, truth: dict, shapes: dict, raws: dict) -> dict[str, dict]:
    """Every candidate's verdict on every command, and the oracle's."""
    results: dict[str, dict] = {}
    for entry in entries:
        ident = entry["id"]
        row: dict = {"group": entry["group"], "cmd": entry["cmd"], "rw": entry["rw"], "fresh": entry["fresh"],
                     "verdicts": {}}
        if ident in invalid:
            row["invalid"] = invalid[ident][1]
            row["excluded_as"] = invalid[ident][0]
        for name in ORDER:
            got = shapes.get(name, {}).get(ident)
            if got is None:
                continue
            if "notrun" in got:
                row["verdicts"][name] = {"verdict": "NOT RUN", "why": [got["notrun"]]}
                continue
            if not entry["truth"]:
                verdict = {"verdict": "ANSWER" if got.get("answer") else "FAIL", "why": ["no ground truth"],
                           "fidelity": None}
            elif ident in invalid:
                verdict = {"verdict": "NOT JUDGED" if invalid[ident][0] == "not judged" else "INVALID",
                           "why": [invalid[ident][1]]}
            else:
                verdict = shape.compare(entry, truth[ident], got)
                if verdict["verdict"] != "PASS" and got.get("answer"):
                    verdict["verdict"] = "ANSWER"
                if verdict["verdict"] == "PASS" and truth[ident].get("exit") != got.get("exit"):
                    verdict["exit_differs"] = [truth[ident].get("exit"), got.get("exit")]
            raw = raws.get(name, {}).get(ident, {})
            if verdict["verdict"] in ("FAIL", "PARTIAL") and NOT_FOUND.search(raw.get("stderr", "") + raw.get("stdout", "")):
                verdict["not_found"] = True
            verdict["secs"] = got.get("secs")
            row["verdicts"][name] = verdict
        parts = [row["verdicts"].get(n, {}).get("verdict") for n in ("wine-cmd", "wine-pwsh", "pwsh-native", "pwsh-compat")]
        parts = [v for v in parts if v]
        if parts and ident not in invalid and entry["truth"]:
            row["verdicts"]["oracle"] = {"verdict": "PASS" if "PASS" in parts else "FAIL", "why": []}
        results[ident] = row
    return results


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--truth", required=True)
    parser.add_argument("--truth-other", default="")
    parser.add_argument("--candidates", required=True)
    parser.add_argument("--out", required=True)
    # judge-only is the rule the hypothesis was registered and first measured with, so it stays the
    # default and decides the verdict; two-judges was written after results were seen and is shown
    # beside it (the comparison table below), never instead of it.
    parser.add_argument("--rule", choices=("two-judges", "judge-only"), default="judge-only",
                        help="judge-only: only checks that fail on the judge itself are not counted (default; the "
                             "registered rule, run 48379107269); two-judges: also exclude what the two Windows "
                             "judges disagree on")
    args = parser.parse_args()
    out_dir = pathlib.Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)

    truth = load(pathlib.Path(args.truth) / "truth" / "shapes.json")
    entries = corpus.CORPUS
    shapes: dict[str, dict] = {}
    raws: dict[str, dict] = {}
    metas: dict[str, dict] = {"truth": load(pathlib.Path(args.truth) / "truth" / "meta.json")}
    if args.truth_other:
        shapes["windows-other"] = load(pathlib.Path(args.truth_other) / "truth" / "shapes.json")
        metas["windows-other"] = load(pathlib.Path(args.truth_other) / "truth" / "meta.json")
    shapes["ps51"] = load(pathlib.Path(args.truth) / "ps51" / "shapes.json")
    for name in ORDER[2:]:
        base = pathlib.Path(args.candidates) / name
        shapes[name] = load(base / "shapes.json")
        raws[name] = load(base / "raw.json")
        metas[name] = load(base / "meta.json")

    other = shapes.get("windows-other") or {}
    invalid = classify(entries, truth, other, args.rule)
    results = score_rows(entries, invalid, truth, shapes, raws)
    # The same artifacts under the other rule, for the comparison line.
    other_rule = "judge-only" if args.rule == "two-judges" else "two-judges"
    results_other_rule = score_rows(entries, classify(entries, truth, other, other_rule), truth, shapes, raws) \
        if other else None
    (out_dir / "results.json").write_text(json.dumps(results, indent=1, sort_keys=True))

    # ------------------------------------------------------- scorecard --
    lines: list[str] = []
    held_out = {e["id"] for e in entries if e["fresh"]}
    set1_ids = {e["id"] for e in entries if held_out_set(e) == 1}
    set2_ids = {e["id"] for e in entries if held_out_set(e) == 2}
    all_entries = entries
    entries = [e for e in entries if not e["fresh"]]
    fresh_results = {i: r for i, r in results.items() if i in set1_ids and r["verdicts"]}
    set2_results = {i: r for i, r in results.items() if i in set2_ids and r["verdicts"]}
    # Main corpus and set 1 only, as in run 48379107269; set 2 is never in it.
    both_results = {i: r for i, r in results.items() if i not in held_out or i in fresh_results}
    results = {i: r for i, r in results.items() if i not in held_out}
    invalid_main = {i: w for i, w in invalid.items() if i not in held_out}
    counts = collections.Counter(e["group"] for e in entries)
    changing = sum(1 for e in entries if e["rw"])
    lines += ["## Scorecard", "",
              f"Corpus: {len(entries)} commands ({counts['cmd']} cmd, {counts['tools']} tools, {counts['ps']} "
              f"PowerShell); {changing} state-changing, {len(entries) - changing} read-only. "
              f"{sum(1 for k, _ in invalid_main.values() if k == 'invalid')} checks do not hold on the judge "
              f"itself and are not counted; {sum(1 for k, _ in invalid_main.values() if k == 'not judged')} are "
              f"not judged, because the two Windows judges disagree about them (rule: {args.rule}); "
              f"{sum(1 for e in entries if not e['truth'])} repair commands have no ground truth.", ""]
    for number, label, ids, set_results in ((1, SET1, set1_ids, fresh_results), (2, SET2, set2_ids, set2_results)):
        if not ids:
            continue
        set_counts = collections.Counter(e["group"] for e in all_entries if held_out_set(e) == number)
        lines += [f"{label[0].upper() + label[1:]}: {len(ids)} commands ({set_counts['cmd']} cmd, "
                  f"{set_counts['tools']} tools, {set_counts['ps']} PowerShell); "
                  + (f"{len(set_results)} have results in this run." if set_results else
                     "not run in this run (no results for it in these artifacts); not counted anywhere below."),
                  ""]
    for name in ["truth", "windows-other"] + ORDER[2:]:
        meta = metas.get(name) or {}
        if meta:
            keep = {k: v for k, v in meta.items() if k in ("powershell", "cmd", "seconds", "entries")}
            start = meta.get("bring_up", {})
            lines.append(f"- `{name}`: {json.dumps(keep)}; started: {start.get('ok')}")
    lines.append("")

    def tally(name: str, group: str | None, rows=None):
        tally_counter = collections.Counter()
        for row in (results if rows is None else rows).values():
            if group and row["group"] != group:
                continue
            verdict = row["verdicts"].get(name)
            if verdict:
                tally_counter[verdict["verdict"]] += 1
        return tally_counter

    def table(rows: dict) -> tuple[list[str], dict[str, dict[str, float]]]:
        """The scorecard of one set of commands: per candidate and group."""
        out = ["| Candidate | Group | PASS | PARTIAL | ANSWER | FAIL | NOT RUN | Scored | Pass rate |",
               "|---|---|---|---|---|---|---|---|---|"]
        rates: dict[str, dict[str, float]] = {}
        for name in ORDER + ["oracle"]:
            for group in GROUPS + [None]:
                tc = tally(name, group, rows)
                scored = tc["PASS"] + tc["PARTIAL"] + tc["ANSWER"] + tc["FAIL"]
                if not scored and not tc["NOT RUN"]:
                    continue
                rate = 100.0 * tc["PASS"] / scored if scored else 0.0
                if scored:
                    rates.setdefault(name, {})[group or "all"] = rate
                out.append(f"| {LABEL[name]} | {group or '**all it ran**'} | {tc['PASS']} | {tc['PARTIAL']} | "
                           f"{tc['ANSWER']} | {tc['FAIL']} | {tc['NOT RUN']} | {scored} | {rate:.1f} % |" if scored else
                           f"| {LABEL[name]} | {group or '**all it ran**'} | 0 | 0 | 0 | 0 | {tc['NOT RUN']} | 0 | "
                           "NOT RUN |")
        return out, rates

    def unexplained_of(rows: dict) -> list:
        return [(i, r) for i, r in rows.items() if "router" in r["verdicts"]
                and r["verdicts"]["router"]["verdict"] in ("FAIL", "PARTIAL")]

    def judge(rows: dict, rates: dict[str, dict[str, float]]) -> tuple[str, str]:
        """The registered criteria (corpus.py) applied to one set of commands:
        supported (the router at least 80 % overall and 60 % in each group,
        and nothing it does not pass left unexplained), killed (under 50 %
        overall, or some group in which no Linux candidate passes half), or
        partly supported. Returns (verdict, the sentence that says why)."""
        best = rates.get("router", {})
        if not best:
            return "NOT RUN", "tur-winshell has no results in this set."
        overall = best.get("all", 0.0)
        present = [g for g in GROUPS if g in best]
        low = min(best[g] for g in present) if present else 0.0
        unexplained = unexplained_of(rows)
        linux = [n for n in ORDER[2:] + ["oracle"] if n in rates]
        dead_groups = [g for g in present if all(rates[n].get(g, 0.0) < 50.0 for n in linux)]
        if overall >= 80 and low >= 60 and not unexplained:
            state = "SUPPORTED"
        elif overall < 50 or dead_groups:
            state = "KILLED"
        else:
            state = "PARTLY SUPPORTED"
        groups = ", ".join(f"{g} {best[g]:.1f} %" for g in present)
        why = (f"tur-winshell passes {overall:.1f} % of what it ran ({groups}); its weakest group passes "
               f"{low:.1f} % (needs 60 %); {len(unexplained)} commands are neither passed nor answered (needs 0); "
               f"overall needs 80 % for supported, under 50 % kills; groups in which no Linux candidate passes "
               f"half: {', '.join(dead_groups) or 'none'}.")
        return state, why

    main_lines, rates = table(results)
    lines += ["### Main corpus", ""] + main_lines + [""]
    if results_other_rule is not None:
        # The same artifacts under both rules: a reader can take the lower.
        old = {i: r for i, r in results_other_rule.items() if i not in held_out}
        lines += [f"Both rules on the main corpus (this table: {args.rule}):", "",
                  "| Candidate | " + " | ".join(r for r in ("two-judges", "judge-only")) + " |", "|---|---|---|"]
        for name in ("router", "wine-cmd", "pwsh-compat", "oracle", "windows-other"):
            cells = []
            for rule in ("two-judges", "judge-only"):
                rows = results if rule == args.rule else old
                tc = tally(name, None, rows)
                scored = tc["PASS"] + tc["PARTIAL"] + tc["ANSWER"] + tc["FAIL"]
                cells.append(f"{tc['PASS']} of {scored} ({100.0 * tc['PASS'] / scored:.1f} %)" if scored else "-")
            lines.append(f"| {LABEL[name]} | " + " | ".join(cells) + " |")
        lines += ["", "Under two-judges the other Windows passes everything that is counted, by construction "
                  "(what it does not pass is what is excluded); its judge-only figure is the control. Excluding "
                  "a check removes it from every candidate's numerator and denominator, so a candidate's rate can "
                  "rise although it loses a pass; take the lower rate as the headline.", ""]
    verdicts = [("main corpus", results, rates)]
    if fresh_results:
        fresh_lines, fresh_rates = table(fresh_results)
        both_lines, both_rates = table(both_results)
        lines += [f"### {SET1[0].upper() + SET1[1:]}", "",
                  f"{len(fresh_results)} commands written on 14 November 2026, before any result was seen. Their "
                  "results have been seen since (run 48379107269), and an agent saw four of the entries; take "
                  "this set as seen.", ""] + fresh_lines + [""]
        lines += [f"### {BOTH[0].upper() + BOTH[1:]}", "",
                  "The same table as run 48379107269's \"both together\"; held-out set 2 is not in it.", ""] \
            + both_lines + [""]
        verdicts += [(SET1, fresh_results, fresh_rates), (BOTH, both_results, both_rates)]
    elif set1_ids:
        lines += [f"### {SET1[0].upper() + SET1[1:]}", "", "Not run in this run: no results for it in these "
                  "artifacts.", ""]
        verdicts.append((SET1, {}, {}))
    if set2_results:
        set2_lines, set2_rates = table(set2_results)
        lines += [f"### {SET2[0].upper() + SET2[1:]}", "",
                  f"{len(set2_results)} commands written on 10 December 2026 by an author who saw no "
                  "implementation and no result, appended after the last fix; reported on its own, never added "
                  "to another set.", ""] + set2_lines + [""]
        verdicts.append((SET2, set2_results, set2_rates))
    elif set2_ids:
        lines += [f"### {SET2[0].upper() + SET2[1:]}", "", "Not run in this run: no results for it in these "
                  "artifacts.", ""]
        verdicts.append((SET2, {}, {}))

    # The router: what is left unexplained (main corpus; the held-out sets'
    # are in gaps.md).
    unexplained = unexplained_of(results)
    silent = [(i, r) for i, r in unexplained if r["verdicts"]["router"].get("not_found")]
    lines += ["### tur-winshell: what it does not pass", "",
              f"Main corpus: not passed and not answered: {len(unexplained)}; of those, left at a bare "
              f"\"not found\": {len(silent)}."]
    for label, set_results in ((SET1, fresh_results), (SET2, set2_results)):
        if set_results:
            lines.append(f"{label[0].upper() + label[1:]}: not passed and not answered: "
                         f"{len(unexplained_of(set_results))}.")
    lines.append("")

    # Timing.
    lines += ["### Seconds per command (median, 90th percentile; main corpus and held-out set 1)", "",
              "| Candidate | Median | p90 |", "|---|---|---|"]
    for name in ORDER:
        secs = sorted(v["secs"] for r in both_results.values() for n, v in r["verdicts"].items()
                      if n == name and isinstance(v.get("secs"), (int, float)))
        if secs:
            lines.append(f"| {LABEL[name]} | {statistics.median(secs):.2f} | {secs[int(len(secs) * 0.9)]:.2f} |")
    lines.append("")

    # Exit codes that agree only as zero/non-zero.
    loose = [(i, n, v["exit_differs"]) for i, r in both_results.items() for n, v in r["verdicts"].items()
             if v.get("exit_differs")]
    lines += [f"Passes whose exit code differs from Windows' in value but not in class (main corpus and "
              f"held-out set 1): {len(loose)}.", ""]

    shown_invalid = {i: w for i, w in invalid.items()
                     if i not in held_out or (i in set1_ids and fresh_results) or (i in set2_ids and set2_results)}
    for kind, title in (("invalid", "Checks that do not hold on the judge (not counted)"),
                        ("not judged", "References the two Windows judges disagree on (not judged, not counted)")):
        listed = {i: why for i, (k, why) in shown_invalid.items() if k == kind}
        if listed:
            lines += [f"### {title}", "", "| Command | Why |", "|---|---|"]
            for ident, why in sorted(listed.items()):
                lines.append(f"| `{ident}` | {why.replace('|', chr(92) + '|')} |")
            lines.append("")

    # Hypothesis: the criteria, applied to each set.
    lines += ["### Hypothesis", "", "| Set | Verdict | Why |", "|---|---|---|"]
    for label, rows, set_rates in verdicts:
        state, why = judge(rows, set_rates)
        lines.append(f"| {label} | **{state}** | {why} |")
    lines.append("")
    state, why = judge(results, rates)
    lines += [f"Main corpus: {why} By the criteria in corpus.py: **{state}**.", ""]
    (out_dir / "summary.md").write_text("\n".join(lines) + "\n")

    # ------------------------------------------------------------ gaps --
    gap: list[str] = ["## Per command", "",
                      "| Command | " + " | ".join(n for n in ORDER + ["oracle"]) + " |",
                      "|---|" + "---|" * (len(ORDER) + 1)]
    short = {"PASS": "pass", "PARTIAL": "partial", "ANSWER": "answer", "FAIL": "FAIL", "NOT RUN": "not run",
             "INVALID": "invalid", "NOT JUDGED": "not judged"}
    for ident, row in {**results, **fresh_results, **set2_results}.items():
        cells = [short.get(row["verdicts"].get(n, {}).get("verdict"), "") for n in ORDER + ["oracle"]]
        gap.append(f"| `{ident}` | " + " | ".join(cells) + " |")
    gap += ["", "## What each candidate got wrong", ""]
    for name in ORDER[2:]:
        gap += [f"### {LABEL[name]}", "", "| Command | Line | Verdict | What differed |", "|---|---|---|---|"]
        for ident, row in {**results, **fresh_results, **set2_results}.items():
            verdict = row["verdicts"].get(name)
            if not verdict or verdict["verdict"] in ("PASS", "INVALID", "NOT JUDGED"):
                continue
            why = ", ".join(str(w) for w in verdict.get("why", []))[:160].replace("|", chr(92) + "|")
            if verdict.get("not_found"):
                why += " (not found)"
            line = row["cmd"][:90].replace("|", chr(92) + "|").replace("`", "'")
            gap.append(f"| `{ident}` | `{line}` | {verdict['verdict']} | {why} |")
        gap.append("")
    (out_dir / "gaps.md").write_text("\n".join(gap) + "\n")
    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main())
