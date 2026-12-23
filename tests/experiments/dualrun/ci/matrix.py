# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The resume matrix's bookkeeping and arithmetic (reports 5.27 and 5.30): no machine, no file, no clock.

The phase (experiment.Experiment.phase_resume_matrix) makes one row per attempt. What a row's outcome means, how
many attempts are enough, the 2x2 table, Fisher's exact test and the reading of the result are decided here, and
were written down in the report before any run. Tested by ci/test_matrix.py.
"""

from __future__ import annotations

import math
import re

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


# -- report 5.30: every power-on from a saved session, and the stop errors ---------------------------------------

FROM_FAST, FROM_HIBERNATION = "Fast Startup", "hibernation"
ANSWERED, SILENT_AGENT = "answered", "silent"
RESUME_TYPE = {FROM_FAST: "0x1", FROM_HIBERNATION: "0x2"}


def power_ons(rows: list[dict]) -> list[dict]:
    """Every power-on from a saved session as a row of its own, for the same table and test as the attempts."""
    return [dict(p, order=r.get("order"), attempt=r.get("attempt")) for r in rows for p in r.get("power_ons") or []]


def pooled(rows: list[dict], attempts: int, history: str) -> dict:
    """The first question of report 5.30: power-ons from Fast Startup and from hibernation together. With the history
    `cold` there is one per attempt, else two. The rules are reading()'s, on twice as many."""
    starts = power_ons(rows)
    result = reading(starts, attempts * (2 if history == FAST else 1))
    result["by_kind"] = {k: count([p for p in starts if p.get("from") == k]) for k in (FROM_FAST, FROM_HIBERNATION)}
    # A power-on whose agent did not answer and that is counted: a stall, or a Windows that came back with a silent agent.
    # The file shows the two apart (report 5.32); in run 51268409935 every one of these was a stall.
    result["agent_silent"] = {o: sum(1 for p in starts if p.get("order") == o and p.get("agent") == SILENT_AGENT
                                     and kind(p) in MEASURED) for o in (TUR, WINDOWS)}
    return result


def after_resume(row: dict) -> bool:
    """A stop error whose Windows had resumed from this attempt's hibernation."""
    return any(e.get("after") == FROM_HIBERNATION for e in row.get("stop_errors") or [])


def stop_error_reading(rows: list[dict], attempts: int) -> dict:
    """The second question of report 5.30: does a stop error follow a resume from hibernation more often with WINDOWS'
    entry first? Counted: attempts whose resumed Windows answered the harness, and so was asked to shut down."""
    table = {}
    for order in (TUR, WINDOWS):
        asked = [r for r in rows if r.get("order") == order and kind(r) == RESUMED and r.get("agent") != SILENT_AGENT]
        table[order] = {"stop error": sum(map(after_resume, asked)), "resumed and answered": len(asked)}
    (t, tn), (w, wn) = (tuple(table[o].values()) for o in (TUR, WINDOWS))
    test = fisher(w, wn - w, t, tn - t)
    said = f"Stop errors after a resume: {w} of {wn} with Windows' entry first, {t} of {tn} with TUR's; one-sided p = {test['one_sided']:.4f}"
    if min(tn, wn) < needed(attempts):
        verdict = "not enough"
        text = f"{said}: too few resumed ({needed(attempts)} per order are needed), nothing is concluded."
    elif t + w == 0:
        verdict = "none"
        text = f"No stop error after {tn + wn} resumes: on this host its rate is below {rate_below(tn + wn):.0%} (95 % confidence)."
    elif test["one_sided"] <= ALPHA:
        verdict, text = "more with Windows' entry first", f"{said}: more often with Windows' entry first, on this host."
    elif test["other_side"] <= ALPHA:
        verdict, text = "more with TUR's entry first", f"{said} (other side {test['other_side']:.4f}): more often with TUR's entry first, on this host."
    else:
        verdict, text = "undetermined", f"{said}: the stop error occurs on this host; whether the order matters is undetermined."
    elsewhere = sum(1 for r in rows for e in r.get("stop_errors") or [] if e.get("after") != FROM_HIBERNATION)
    return {"table": table, "fisher": {k: round(v, 5) for k, v in test.items()}, "verdict": verdict, "text": text,
            "not_after_a_resume_from_hibernation": elsewhere}


# Run 51242775389: the two records of one crash were under half a minute apart, two crashes in a row 297 s.
SAME_CRASH_S = 120


def _number(text) -> int | None:
    try:
        return int(str(text), 0)
    except ValueError:
        return None


def new_stop_errors(record: dict, seen: set, parse) -> list[dict]:
    """The stop errors in Windows' answer to guestscripts.STOP_ERRORS that are not in `seen` (which is added to), oldest
    first: when they were logged, the code and the four parameters as logged, and the module if a report's fault bucket
    names one. A crash is one BugCheck record; a Kernel-Power 41 with a code but no BugCheck record within SAME_CRASH_S
    is one too (the dump may have failed). A 41 with code 0 is a power cut."""
    def many(name: str) -> list[dict]:
        value = record.get(name)
        return [e for e in (value if isinstance(value, list) else [value]) if isinstance(e, dict) and parse(e.get("t")) is not None]

    crashes = []
    for e in many("bugchecks"):
        found = re.match(r"\s*(0x[0-9a-fA-F]+)\s*\(([^)]*)\)", str(e.get("bugcheck")))
        crashes.append({"t": e["t"], "source": "BugCheck 1001", "code": found.group(1) if found else str(e.get("bugcheck"))[:60],
                        "parameters": [p.strip() for p in found.group(2).split(",")] if found else [], "report": e.get("report")})
    for e in many("power"):
        code = _number(e.get("code"))
        if code and not any(abs(parse(c["t"]) - parse(e["t"])) <= SAME_CRASH_S for c in crashes):
            crashes.append({"t": e["t"], "source": "Kernel-Power 41", "code": f"0x{code:08x}",
                            "parameters": [f"0x{_number(p) or 0:016x}" for p in e.get("parameters") or []], "report": None})
    new = []
    for c in sorted(crashes, key=lambda c: parse(c["t"])):
        c.update(module=None, offset=None, module_from="Windows logged no module")
        for r in many("reports"):
            named = re.search(r"([A-Za-z0-9_-]+(?:\.sys)?)!([\w:~?@$]*)(?:\+(0x[0-9a-fA-F]+))?", str(r.get("bucket") or ""))
            same = _number("0x" + str((r.get("signature") or [""])[0]).lower().removeprefix("0x")) == _number(c["code"])
            if named and same and 0 <= parse(r["t"]) - parse(c["t"]) + 60 <= 1800:
                module = named.group(1)
                c.update(module=re.sub(r"^(?:0x)?[0-9A-Fa-f]+_(?:[0-9a-fA-F]{8}_)?", "", module), offset=named.group(3),
                         module_from=f"the fault bucket: {str(r['bucket'])[:120]}")
        # One crash can be read first as a 41 alone and later with its BugCheck record: the same within SAME_CRASH_S.
        if not any(code == c["code"] and abs(t - parse(c["t"])) <= SAME_CRASH_S for code, t in seen):
            new.append(c)
        seen.add((c["code"], parse(c["t"])))
    return new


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

    The FIRST boot type after the hibernation is this power-on's; a later one is a Windows that restarted itself since
    (report 5.30; 5.27's code took the last). Resumed: it is 0x2. If Windows logged no boot type since, its boot time
    decides (it does not change across a resume). Neither readable: not done, never a guess."""
    mark, now = parse(before.get("now")), parse(after.get("now"))
    if mark is None or now is None:
        return f"{NOT_DONE}: Windows' clock was not read", ""
    events = after_mark(after.get("boot_types"), mark, now, parse)
    if events:
        said = str(events[0].get("type"))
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


def by_windows_log(events: list[dict], mark: float | None, now: float | None, parse, resumed: str) -> tuple[str | None, str]:
    """What a power-on whose agent was silent was, from Windows' log read in the NEXT start (report 5.30): (RESUMED |
    FRESH | None, why). `events`: that start's end record; `mark`: Windows' clock just before the session was saved;
    `resumed`: the boot type a resume of this kind logs.

    Every start logs one boot type, the reading start too, and its own is the last. So the silent power-on logged one
    only if there are two or more after the mark, and the first is its own. A single one says nothing about it. For a
    resume, no start of Windows (Kernel-General 12) may lie between the mark and that record: Windows' boot time is then
    still the one from before."""
    if mark is None:
        return None, "Windows' clock before the saved session was not read"
    until = now if now is not None else float("inf")
    types = [(parse(e["t"]), found.group(1)) for e in after_mark(events, mark, until, parse)
             if e.get("p") == "Kernel-Boot" and e.get("id") == 27
             and (found := re.search(r"boot type was (0x[0-9a-f]+)", str(e.get("m")).lower()))]
    if len(types) < 2:
        return None, "Windows logged no boot type for this power-on"
    at, said = types[0]
    if said == "0x0":
        return FRESH, "Windows logged boot type 0x0 for it (read in the next start)"
    if said != resumed:
        return None, f"Windows logged boot type {said} for it, {resumed} was expected"
    if any(e.get("p") == "Kernel-General" and e.get("id") == 12 and parse(e["t"]) < at - 1
           for e in after_mark(events, mark, until, parse)):
        return None, f"Windows logged {said}, but also a new start before it"
    return RESUMED, f"Windows logged boot type {said} and no new start (read in the next start)"


def stopped_at(row: dict) -> str | None:
    """The first step of the attempt that was not done: where a failure belongs."""
    return next((f"{s['name']}: {s['result'].split(':', 1)[0]}" for s in row.get("steps") or [] if s["result"] != "done"), None)


def no_answer(row: dict) -> bool:
    """TUR's agent did not answer after a power-on of this attempt, from Fast Startup or from hibernation, whatever the
    reason. Until report 5.32 only the hibernation's was marked, so that a stall at Fast Startup looked different."""
    return row.get("agent") == SILENT_AGENT or any(p.get("agent") == SILENT_AGENT for p in row.get("power_ons") or [])


def compact(rows: list[dict]) -> str:
    """Every outcome in one short line, for the heartbeat's check run: it outlives a lost runner."""
    letter = {RESUMED: "R", FRESH: "F", STALLED: "S", FAST_SHUTDOWN: "d", FAST_RESUME: "f", NOT_DONE: "x"}
    return " ".join(f"{r.get('attempt')}{'T' if r.get('order') == TUR else 'W'}:{letter.get(kind(r), '?')}"
                    + ("~" if no_answer(r) else "") + ("!" if r.get("stop_errors") else "") for r in rows)


def said_of(errors: list[dict] | None) -> str:
    """An attempt's stop errors in one cell."""
    return "; ".join(f"{e['code']} ({', '.join(e.get('parameters') or [])}), after {e.get('after')}, module: "
                     f"{(e['module'] + ' ' + str(e.get('offset') or '')).strip() if e.get('module') else 'not logged'}, "
                     f"restarted by itself: {'yes' if e.get('restarted_by_itself') else 'no'}" for e in errors or [])


def button_said(row: dict) -> str | None:
    """The power button at the attempt's last shutdown: None if this run did not record it."""
    if "last_shutdown_button" not in row:
        return None
    pressed = row["last_shutdown_button"]
    return "not needed" if not pressed else f"after {pressed.get('pressed_after_s')} s, " + (
        "obeyed" if pressed.get("obeyed") else "not obeyed")


FIRST_ASKED_S = 40              # when a resumed agent was first asked, in the runs before report 5.32

COLUMNS = [("Attempt", "attempt"), ("Order", "order"), ("Start from Fast Startup", "fast_startup_boot_type"),
           ("Fast Startup shutdown (s)", "fast_startup_shutdown_seconds"),
           ("Hibernate (s)", "hibernate_seconds"),
           ("Image verified", "image_verified"), ("Outcome", "outcome"), ("At step", "step"), ("Agent had answered by (s)", "seconds_to_agent"),
           ("Boot type", "boot_type"), ("Agent", "agent"),
           ("Last shutdown (s)", "last_shutdown_seconds"), ("Power button at it", "button_said"),
           ("Stop errors", "stop_errors_said"), ("Why", "why"), ("Attempt took (s)", "seconds"), ("Host processor", "cpu"),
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
    lines = ["# The resume matrix (reports 5.27 and 5.30)", "", f"History of the hibernated session: {record.get('history')}.", "",
             f"{len(rows)} of {asked} attempts recorded. R = resumed, F = fresh start, S = stalled, "
             f"d and f = Fast Startup shutdown or resume failed (counted in question 1's table, not in the table of the hibernations alone), x = not done, "
             f"~ = TUR's agent did not answer after a power-on, stalled or not, ! = a stop error: "
             f"{compact(rows) or 'none yet'}", "",
             f"A resumed agent does not announce itself, it is asked, first {record.get('first_asked_after_s', FIRST_ASKED_S)} s "
             "after the power-on: \"had answered by\" is an upper bound, not the time the resume took.", "",
             "| " + " | ".join(name for name, _ in COLUMNS) + " |", "|" + "---|" * len(COLUMNS)]
    lines += ["| " + " | ".join(cell(dict(r, step=stopped_at(r), stop_errors_said=said_of(r.get('stop_errors')), button_said=button_said(r)).get(key)) for _, key in COLUMNS) + " |" for r in rows]
    result = record.get("pooled")
    if result:
        lines += ["", "**Question 1 (report 5.30): every power-on from a saved session**", "",
                  "| Order | Resumed | of which TUR's agent silent (by Windows' log) | Not resumed | of which stalled "
                  "| From Fast Startup: resumed, not | From hibernation: resumed, not | Not counted |",
                  "|---|---|---|---|---|---|---|---|"]
        for o in (TUR, WINDOWS):
            c = result["counts"][o]
            split = [f"{k[o][RESUMED]}, {k[o]['not resumed']}" for k in result["by_kind"].values()]
            quiet = sum(1 for p in power_ons(rows) if p.get("order") == o and p.get("agent") == SILENT_AGENT and kind(p) == RESUMED)
            lines.append(f"| {o} | {c[RESUMED]} | {quiet} | {c['not resumed']} | {c[STALLED]} | {split[0]} | {split[1]} | {c[NOT_DONE]} |")
        lines += ["", f"**Reading** (rules fixed before the run): {result['text']}"]
    errors = record.get("stop_error_reading")
    if errors:
        lines += ["", "**Question 2 (report 5.30): stop errors after a resume from hibernation**", "",
                  "| Order | Resumed and answered | Stop error afterwards |", "|---|---|---|"]
        lines += [f"| {o} | {errors['table'][o]['resumed and answered']} | {errors['table'][o]['stop error']} |" for o in (TUR, WINDOWS)]
        lines += ["", f"**Reading** (rules fixed before the run): {errors['text']}", "",
                  f"Stop errors at any other place: {errors['not_after_a_resume_from_hibernation']}."]
    result = record.get("reading")
    if result and record.get("pooled"):
        lines += ["", "**Beside question 1: the resumes from hibernation alone**, as report 5.27 counted them (no conclusion "
                      "is drawn from this part of the data by itself)"]
    if result:
        counts, test = result["counts"], result["fisher"]
        lines += ["", "| Order | Resumed | Not resumed | of which fresh start | of which stalled "
                      "| Fast Startup failed (not in this table; in question 1's) | Not done (not counted) |", "|---|---|---|---|---|---|---|"]
        lines += [f"| {o} | {counts[o][RESUMED]} | {counts[o]['not resumed']} | {counts[o][FRESH]} | {counts[o][STALLED]} "
                  f"| {sum(counts[o][k] for k in BEFORE)} | {counts[o][NOT_DONE]} |" for o in (TUR, WINDOWS)]
        lines += ["", f"Fisher's exact test: one-sided (more failures with TUR's entry first) p = {test['one_sided']}, "
                      f"two-sided p = {test['two_sided']}.", "",
                  f"**Reading** (rules fixed before the run, report 5.27): {result['text']}"]
    if record.get("stopped"):
        lines += ["", f"Stopped early: {record['stopped']}"]
    return "\n".join(lines) + "\n"
