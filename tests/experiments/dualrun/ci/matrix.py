# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The resume matrix's bookkeeping and arithmetic (report 5.27): no machine, no file, no clock.

The phase (experiment.Experiment.phase_resume_matrix) makes one row per attempt. What a row's outcome means, how
many attempts are enough, the 2x2 table, Fisher's exact test and the reading of the result are decided here, and
were written down in the report before any run. Tested by ci/test_matrix.py.
"""

from __future__ import annotations

import math

TUR, WINDOWS = "TUR first", "Windows first"
RESUMED, FRESH, STALLED, NOT_DONE = "resumed", "fresh start", "stalled", "not done"
MEASURED = (RESUMED, FRESH, STALLED)              # what the 2x2 table counts: a verified hibernation was powered on
# History `fast-startup`: Windows failed BEFORE the hibernation. Measurements, but of another thing: never in the table.
FAST_SHUTDOWN, FAST_RESUME = "Fast Startup shutdown failed", "Fast Startup resume failed"
BEFORE = (FAST_SHUTDOWN, FAST_RESUME)

# What the session that is hibernated has behind it, and the steps of an attempt (each a record as in ci/parts.py).
FAST, COLD = "fast-startup", "cold"
STEPS = {COLD: ["order", "start", "hibernate", "power-on"],
         FAST: ["order", "start", "fast-startup-shutdown", "start-from-fast-startup", "hibernate", "power-on"]}
ALPHA = 0.05                    # one-sided, fixed before the run
CONFIDENCE = 0.95


def orders(attempts: int, first: str) -> list[str]:
    """The entry order of every attempt: alternating, `first` first."""
    other = WINDOWS if first == TUR else TUR
    return [first if n % 2 == 0 else other for n in range(attempts)]


def needed(attempts: int) -> int:
    """How many MEASURED attempts per order make the phase "ran": three quarters of those asked, rounded up (6 of 8
    in the full matrix, 3 of 4, 2 of 2). Nothing excuses fewer, not even a recorded reason to stop: the phase is
    then "not done", and the reason is named. An attempt that failed at Fast Startup is not one of them."""
    return math.ceil(attempts / 2 * 0.75)


def kind(row: dict) -> str:
    """The row's outcome without its reason."""
    return str(row.get("outcome", NOT_DONE)).split(":", 1)[0]


def count(rows: list[dict]) -> dict:
    """Per order: every outcome's number, the measured ones, those that resumed and those that did not."""
    out = {}
    for order in (TUR, WINDOWS):
        kinds = [kind(r) for r in rows if r.get("order") == order]
        out[order] = {k: kinds.count(k) for k in (*MEASURED, *BEFORE, NOT_DONE)}
        out[order]["measured"] = sum(kinds.count(k) for k in MEASURED)
        out[order]["not resumed"] = out[order][FRESH] + out[order][STALLED]
    return out


def fisher(a: int, b: int, c: int, d: int) -> dict:
    """Fisher's exact test of [[a, b], [c, d]]: `one_sided` is the chance, with both margins fixed and no
    association, of a table with `a` or more in the first cell; `other_side` of `a` or fewer; `two_sided` the sum
    over all tables no more likely than this one. Exact integers until the last division."""
    row, column, total = a + b, a + c, a + b + c + d
    if min(a, b, c, d) < 0:
        raise ValueError("a count is negative")
    ways = {x: math.comb(column, x) * math.comb(total - column, row - x)
            for x in range(max(0, row + column - total), min(row, column) + 1)}
    every = sum(ways.values())
    return {"one_sided": sum(w for x, w in ways.items() if x >= a) / every,
            "other_side": sum(w for x, w in ways.items() if x <= a) / every,
            "two_sided": sum(w for w in ways.values() if w <= ways[a]) / every}


def rate_below(tries: int) -> float | None:
    """No failure in `tries` independent tries: the failure rate is below this at 95 % (the exact bound)."""
    return 1 - (1 - CONFIDENCE) ** (1 / tries) if tries > 0 else None


def enough(rows: list[dict], attempts: int) -> bool:
    counts = count(rows)
    return all(counts[order]["measured"] >= needed(attempts) for order in (TUR, WINDOWS))


def reading(rows: list[dict], attempts: int) -> dict:
    """The table, the test and what the result means, by the rules of report 5.27."""
    counts = count(rows)
    t, w = counts[TUR], counts[WINDOWS]
    test = fisher(t["not resumed"], t[RESUMED], w["not resumed"], w[RESUMED])
    failures, tries = t["not resumed"] + w["not resumed"], t["measured"] + w["measured"]
    if not enough(rows, attempts):
        verdict, text = "not enough", (
            f"Not enough attempts were measured ({t['measured']} with TUR's entry first, {w['measured']} with Windows' "
            f"first; {needed(attempts)} of each are needed): nothing is concluded about the order.")
        early = sum(counts[o][k] for o in (TUR, WINDOWS) for k in BEFORE)
        text += f" {early} attempts failed already at Fast Startup, before the hibernation." if early else ""
    elif failures == 0:
        verdict, text = "no failure", (
            f"No resume failed in {tries}: on this host the failure rate of this sequence is below "
            f"{rate_below(tries):.0%} (95 % confidence). The entry order alone does not explain the earlier failures; "
            "this host cannot say whether the order matters where resumes do fail.")
    elif test["one_sided"] <= ALPHA:
        verdict, text = "TUR's order fails more", (
            f"Resumes failed more often with TUR's entry first ({t['not resumed']} of {t['measured']}) than with "
            f"Windows' first ({w['not resumed']} of {w['measured']}); one-sided p = {test['one_sided']:.4f}: the order "
            "matters on this host.")
    elif test["other_side"] <= ALPHA:
        verdict, text = "Windows' order fails more", (
            f"Resumes failed more often with WINDOWS' entry first ({w['not resumed']} of {w['measured']}) than with "
            f"TUR's ({t['not resumed']} of {t['measured']}); p = {test['other_side']:.4f} on that side: the opposite "
            "of what was suspected. TUR's entry first is not what makes resumes fail here.")
    else:
        verdict, text = "undetermined", (
            f"Failures: {t['not resumed']} of {t['measured']} with TUR's entry first, {w['not resumed']} of "
            f"{w['measured']} with Windows' first; one-sided p = {test['one_sided']:.4f}: undetermined."
            + (" Resumes failed with Windows' entry first too, so TUR's entry first is not needed for a failure."
               if w["not resumed"] else ""))
    return {"counts": counts, "fisher": {k: round(v, 5) for k, v in test.items()}, "failures": failures,
            "measured": tries, "needed_per_order": needed(attempts), "verdict": verdict, "text": text}


# -- one attempt's outcome ---------------------------------------------------------------------------------------

BOOT_SAME_S = 30                # Windows' own boot time is taken as unchanged within this


def after_mark(events: list, mark: float, now: float, parse) -> list[dict]:
    """The boot-type events written after `mark` (Windows' clock just before it was told to hibernate) and not
    after `now`: Setup's first start, with Windows' clock off by hours, left some dated in the future."""
    return sorted((e for e in events or [] if isinstance(e, dict) and parse(e.get("t")) is not None
                   and mark <= parse(e["t"]) <= now + 60), key=lambda e: parse(e["t"]))


def answered(before: dict, after: dict, parse) -> tuple[str, str]:
    """The outcome of a power-on in which TUR's agent answered: (outcome, why). `before` and `after` are Windows'
    answers to guestscripts.BOOT_NOW: just before `shutdown /h`, and in the start that followed.

    Resumed: Windows logged boot type 0x2 after the hibernation. If it logged no boot type since, its boot time
    decides (it does not change across a resume). Neither readable: not done, never a guess."""
    mark, now = parse(before.get("now")), parse(after.get("now"))
    if mark is None or now is None:
        return f"{NOT_DONE}: Windows' clock was not read", ""
    events = after_mark(after.get("boot_types"), mark, now, parse)
    if events:
        said = str(events[-1].get("type"))
        if said == "0x2":
            return RESUMED, "Windows logged boot type 0x2"
        if said == "0x0":
            return FRESH, "Windows logged boot type 0x0: it started afresh and did not use the image"
        return f"{NOT_DONE}: Windows logged boot type {said} after a hibernation", ""
    old, new = parse(before.get("boot")), parse(after.get("boot"))
    if old is None or new is None:
        return f"{NOT_DONE}: neither a boot type nor Windows' boot time was read", ""
    if abs(new - old) <= BOOT_SAME_S:
        return RESUMED, "no boot type logged yet; Windows' boot time is the one from before the hibernation"
    return FRESH, "no boot type logged; Windows' boot time is new"


def stopped_at(row: dict) -> str | None:
    """The first step of the attempt that was not done: where a failure belongs."""
    return next((f"{s['name']}: {s['result'].split(':', 1)[0]}" for s in row.get("steps") or [] if s["result"] != "done"), None)


def compact(rows: list[dict]) -> str:
    """Every outcome in one short line, for the heartbeat's check run: it outlives a lost runner."""
    letter = {RESUMED: "R", FRESH: "F", STALLED: "S", FAST_SHUTDOWN: "d", FAST_RESUME: "f", NOT_DONE: "x"}
    return " ".join(f"{r.get('attempt')}{'T' if r.get('order') == TUR else 'W'}:{letter.get(kind(r), '?')}" for r in rows)


COLUMNS = [("Attempt", "attempt"), ("Order", "order"), ("Start from Fast Startup", "fast_startup_boot_type"),
           ("Hibernate (s)", "hibernate_seconds"),
           ("Image verified", "image_verified"), ("Outcome", "outcome"), ("At step", "step"), ("To agent (s)", "seconds_to_agent"),
           ("Boot type", "boot_type"), ("Why", "why"), ("Attempt took (s)", "seconds"), ("Host processor", "cpu"),
           ("Files", "files")]


def markdown(record: dict) -> str:
    """matrix.md: the rows so far, then the table and the reading."""
    def cell(value) -> str:
        if isinstance(value, bool):
            value = "yes" if value else "no"
        if isinstance(value, list):
            value = ", ".join(map(str, value))
        return "–" if value in (None, "") else " ".join(str(value).split()).replace("|", "\\|")[:300]

    rows, asked = record.get("rows") or [], record.get("attempts_asked") or 0
    lines = ["# The resume matrix (report 5.27)", "", f"History of the hibernated session: {record.get('history')}.", "",
             f"{len(rows)} of {asked} attempts recorded. R = resumed, F = fresh start, S = stalled, "
             f"d and f = Fast Startup shutdown or resume failed (not counted), x = not done: "
             f"{compact(rows) or 'none yet'}", "",
             "| " + " | ".join(name for name, _ in COLUMNS) + " |", "|" + "---|" * len(COLUMNS)]
    lines += ["| " + " | ".join(cell(dict(r, step=stopped_at(r)).get(key)) for _, key in COLUMNS) + " |" for r in rows]
    result = record.get("reading")
    if result:
        counts, test = result["counts"], result["fisher"]
        lines += ["", "| Order | Resumed | Not resumed | of which fresh start | of which stalled "
                      "| Fast Startup failed (not counted) | Not done (not counted) |", "|---|---|---|---|---|---|---|"]
        lines += [f"| {o} | {counts[o][RESUMED]} | {counts[o]['not resumed']} | {counts[o][FRESH]} | {counts[o][STALLED]} "
                  f"| {sum(counts[o][k] for k in BEFORE)} | {counts[o][NOT_DONE]} |" for o in (TUR, WINDOWS)]
        lines += ["", f"Fisher's exact test: one-sided (more failures with TUR's entry first) p = {test['one_sided']}, "
                      f"two-sided p = {test['two_sided']}.", "",
                  f"**Reading** (rules fixed before the run, report 5.27): {result['text']}"]
    if record.get("stopped"):
        lines += ["", f"Stopped early: {record['stopped']}"]
    return "\n".join(lines) + "\n"
