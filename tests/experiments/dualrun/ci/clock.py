# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The clock run's conditions, bookkeeping and reading (report 5.32): no machine, no file, no clock.

The question: does another clock for the stand-in PC, or the absence of its second serial port, avoid the stalls at the
start from Fast Startup? The phase (experiment.Experiment.clock_run) makes one row per attempt; what the stand-in PC is
made of in each condition, the order of the attempts, the counts and the rules that read them are here, and were written
down in the report before any run. Tested by ci/test_clock.py.

A condition is one clock and one or two serial ports:

  today     no option about time: QEMU's HPET, whose interrupt goes through the I/O APIC (line 0, pin 2), as in every run
            so far
  hyperv    the Hyper-V clock and its per-processor timers, with exactly what QEMU's documentation says they require
            (hv-stimer: hv-vpindex, hv-synic, hv-time): that interrupt does not pass through the I/O APIC
  invtsc    the processor's time counter declared invariant (QEMU hides that unless migratable=no): nearer a real PC,
            but no public documentation says that Windows then stops using the HPET's interrupt, so it is looked at first
"""

from __future__ import annotations

import math

import matrix
from matrix import FAST_SHUTDOWN, FRESH, NOT_DONE, RESUMED, STALLED, fisher, kind, rate_below

TODAY, HYPERV, INVTSC = "today", "hyperv", "invtsc"
CLOCKS = {TODAY: {}, HYPERV: {"hyperv": ["hv-vpindex", "hv-synic", "hv-time", "hv-stimer"]},
          INVTSC: {"cpu_extra": "migratable=no,invtsc=on"}}
ONE_PORT = "-one-port"
CONDITIONS = [clock + ports for clock in CLOCKS for ports in ("", ONE_PORT)]
STEPS = ["start", "fast-startup-shutdown", "start-from-fast-startup", "shutdown"]
# Line 0 below this rate is quiet. Good resumes of run 51268409935 had about 1,000 a second (43,000 in 41 s).
QUIET_PER_S = 10.0
DROP_AFTER = 2                  # a condition that measured nothing twice in a row is not tried again


def split(condition: str) -> tuple[str, bool]:
    """The clock, and whether the second serial port is there."""
    return condition.removesuffix(ONE_PORT), not condition.endswith(ONE_PORT)


def parse(text: str) -> list[str]:
    """The conditions of `--clock-conditions`; [] when the clock run is not asked for. ValueError says what is wrong."""
    names = [n.strip() for n in text.split(",") if n.strip()]
    unknown = [n for n in names if n not in CONDITIONS]
    if unknown:
        raise ValueError(f"unknown condition {', '.join(unknown)} (the conditions: {', '.join(CONDITIONS)})")
    if len(set(names)) != len(names):
        raise ValueError("a condition is named twice")
    if names and (TODAY not in names or len(names) < 2):
        raise ValueError(f"the clock run compares with '{TODAY}': name it and at least one other condition")
    return names


def machine(condition: str) -> dict:
    """What the condition changes in the stand-in PC's description (experiment.pc_cfg)."""
    clock, second = split(condition)
    return dict(CLOCKS[clock], second_channel=second)


def plan(conditions: list[str], attempts: int) -> list[str]:
    """The condition of every attempt: whole blocks with each condition once (`attempts` rounded down to them). From block
    to block the places rotate, and with an even number of conditions each follows each other one equally often after as
    many blocks as there are conditions, so that neither the host's drift nor the attempt before favours one."""
    n = len(conditions)
    first = [0] + [(k + 1) // 2 if k % 2 else n - k // 2 for k in range(1, n)]
    return [conditions[(place + block) % n] for block in range(attempts // n) for place in first]


def needed(blocks: int) -> int:
    """Measured attempts per condition for its part to be done: three quarters of those asked, rounded up."""
    return max(1, math.ceil(blocks * 3 / 4))


MEASURED = (RESUMED, FRESH, STALLED)              # a verified Fast Startup session was powered on


def count(rows: list[dict], conditions: list[str]) -> dict:
    out = {}
    for name in conditions:
        kinds = [kind(r) for r in rows if r.get("condition") == name]
        out[name] = {k: kinds.count(k) for k in (*MEASURED, FAST_SHUTDOWN, NOT_DONE)}
        out[name]["measured"] = sum(kinds.count(k) for k in MEASURED)
    return out


def rate(first: dict | None, last: dict | None, line: str = "0") -> float | None:
    """How often a second an interrupt line fired between two readings (stallcpu.clock_sample)."""
    try:
        seconds = last["at_s"] - first["at_s"]
        return round((last["lines"].get(line, 0) - first["lines"].get(line, 0)) / seconds, 1) \
            if seconds > 0 and last["lines"] and first["lines"] else None
    except (TypeError, KeyError):
        return None


def line_reading(rows: list[dict], conditions: list[str], probe: dict | None = None) -> dict:
    """Is the clock's line through the I/O APIC quiet? Per clock, from every start that answered."""
    out = {}
    for clock in CLOCKS:
        rates = [r.get(k) for r in rows if split(str(r.get("condition")))[0] == clock
                 for k in ("clock_line_cold_per_s", "clock_line_return_per_s") if r.get(k) is not None]
        if probe and probe.get("clock") == clock and probe.get("clock_line_per_s") is not None:
            rates.append(probe["clock_line_per_s"])
        if rates:
            out[clock] = {"readings": len(rates), "least": min(rates), "most": max(rates), "quiet": max(rates) < QUIET_PER_S}
    return out


def factors(conditions: list[str]) -> list[dict]:
    """The comparisons the conditions allow: each other clock against today's over the same ports, and one port against two
    over the same clocks."""
    found = []
    for clock in (HYPERV, INVTSC):
        ports = [p for p in ("", ONE_PORT) if clock + p in conditions and TODAY + p in conditions]
        if ports:
            found.append({"name": f"clock {clock}", "clock": clock, "changed": [clock + p for p in ports], "as today": [TODAY + p for p in ports]})
    clocks = [c for c in CLOCKS if c in conditions and c + ONE_PORT in conditions]
    if clocks:
        found.append({"name": "no second port", "clock": None, "changed": [c + ONE_PORT for c in clocks], "as today": clocks})
    return found


def reading(rows: list[dict], conditions: list[str], blocks: int, probe: dict | None = None) -> dict:
    """The counts and what they mean, by the rules of report 5.32."""
    counts, lines = count(rows, conditions), line_reading(rows, conditions, probe)
    result: dict = {"counts": counts, "clock_line": lines, "factors": []}
    for factor in factors(conditions):
        (c, cn), (t, tn) = ((sum(counts[n][STALLED] for n in factor[side]), sum(counts[n]["measured"] for n in factor[side]))
                            for side in ("changed", "as today"))
        test = fisher(t, tn - t, c, cn - c)
        least = needed(blocks) * len(factor["changed"])
        said = f"{factor['name']}: {c} of {cn} stalled, {t} of {tn} without the change; one-sided p = {test['one_sided']:.4f}"
        quiet = lines.get(factor["clock"], {}).get("quiet") if factor["clock"] else None
        # A stall is a fact however few attempts there were; the absence of stalls needs the number.
        if c:
            verdict, text = "does not avoid it", f"{said}. A stall happened with the change: it does not avoid them."
            if test["one_sided"] <= matrix.ALPHA:
                verdict, text = "fewer, not none", f"{said}. Fewer with the change, but it does not avoid them."
        elif min(cn, tn) < least:
            verdict, text = "not enough", f"{said}. Too few measured ({least} on each side are needed): nothing is concluded."
        elif t == 0:
            verdict, text = "no stall anywhere", (f"{said}. No stall on either side: on this host the rate is below "
                                                  f"{rate_below(cn + tn):.0%} (95 % confidence), and the change cannot be judged here.")
        elif test["one_sided"] <= matrix.ALPHA:
            verdict, text = "avoids it here", f"{said}. No stall with the change, and chance is an unlikely reason, on this host."
        else:
            verdict, text = "not refuted", (f"{said}. No stall with the change, but this many attempts cannot tell that from chance: "
                                            f"its rate is below {rate_below(cn):.0%} (95 % confidence).")
        result["factors"].append(dict(factor, stalled=c, measured=cn, stalled_as_today=t, measured_as_today=tn,
                                      p_one_sided=round(test["one_sided"], 5), line_quiet=quiet, verdict=verdict, text=text))
    result["long_run"] = long_run(result["factors"])
    return result


def long_run(read: list[dict]) -> str:
    """Is the long alternating run with the other clock worth its two hours? The rules of report 5.32, in their order."""
    clocks = [f for f in read if f["clock"]]
    said = []
    for f in clocks:
        if f["line_quiet"] is False:
            said.append(f"{f['name']}: not worth doing: the clock's line through the I/O APIC still fires, so this setting does not do what it was chosen for.")
        elif f["stalled"]:
            said.append(f"{f['name']}: not worth doing: a stall happened with it, so it is not the remedy.")
        elif f["verdict"] == "avoids it here":
            said.append(f"{f['name']}: not needed to show that the clock matters on this host; use it in the entry-order run instead of alternating it.")
        elif f["verdict"] == "not refuted" and f["line_quiet"]:
            said.append(f"{f['name']}: worth doing: no stall with it, stalls without it, and too few attempts here to know.")
        else:
            said.append(f"{f['name']}: undecided: {f['verdict']}" + ("" if f["line_quiet"] else ", and the line was not read") + ".")
    port = next((f for f in read if not f["clock"]), None)
    if port and port["verdict"] in ("not refuted", "avoids it here"):
        said.append("No stall without the second port, stalls with it: a longer run should first be made without that port.")
    return " ".join(said) or "No other clock was compared."


def compact(rows: list[dict]) -> str:
    letter = {RESUMED: "R", FRESH: "F", STALLED: "S", FAST_SHUTDOWN: "d", NOT_DONE: "x"}
    return " ".join(f"{r.get('attempt')}:{r.get('condition')}={letter.get(kind(r), '?')}" + ("!" if r.get("stop_errors") else "")
                    for r in rows)


COLUMNS = [("Attempt", "attempt"), ("Condition", "condition"), ("Outcome", "outcome"), ("At step", "step"),
           ("Boot type", "boot_type"), ("Cold start to agent (s)", "cold_start_seconds_to_agent"),
           ("Fast Startup shutdown (s)", "fast_startup_shutdown_seconds"), ("Return to agent (s)", "seconds_to_agent"),
           ("Last shutdown (s)", "last_shutdown_seconds"), ("Clock line, cold start (per s)", "clock_line_cold_per_s"),
           ("Clock line, return (per s)", "clock_line_return_per_s"), ("Processors at a stall", "processors"),
           ("Stop errors", "stop_errors_said"), ("Attempt took (s)", "seconds"), ("Files", "files")]


def markdown(record: dict) -> str:
    """clock.md: the rows so far, then the counts and the reading."""
    def cell(value) -> str:
        if isinstance(value, dict):
            value = ", ".join(f"{k}: {v}" for k, v in value.items())
        if isinstance(value, list):
            value = ", ".join(map(str, value))
        return "–" if value in (None, "") else " ".join(str(value).split()).replace("|", "\\|")[:300]

    def table(head: list[str], body: list[list]) -> list[str]:
        return ["| " + " | ".join(head) + " |", "|" + "---|" * len(head)] + ["| " + " | ".join(map(cell, line)) + " |" for line in body] + [""]

    rows = record.get("rows") or []
    lines = ["# The clock run (report 5.32)", "",
             f"{len(rows)} of {record.get('attempts_planned')} attempts recorded. R = resumed from Fast Startup, F = fresh start, "
             f"S = stalled, d = the Fast Startup shutdown failed, x = not done, ! = a stop error: {compact(rows) or 'none yet'}", ""]
    lines += table([name for name, _ in COLUMNS], [[dict(r, step=matrix.stopped_at(r), stop_errors_said=matrix.said_of(
        r.get("stop_errors"))).get(key) for _, key in COLUMNS] for r in rows])
    probe = record.get("probe")
    if probe:
        lines += [f"One cold start with the clock `{probe.get('clock')}`, not an attempt: {cell({k: v for k, v in probe.items() if k != 'clock'})}.", ""]
    result = record.get("reading")
    if result:
        lines += table(["Condition", "Stalled", "Resumed", "Fresh start", "Fast Startup shutdown failed (not counted)", "Not done (not counted)"],
                       [[n, c[STALLED], c[RESUMED], c[FRESH], c[FAST_SHUTDOWN], c[NOT_DONE]] for n, c in result["counts"].items()])
        lines += table(["Clock", "Readings of its line through the I/O APIC", "Least (per s)", "Most (per s)", "Quiet"],
                       [[n, v["readings"], v["least"], v["most"], "yes" if v["quiet"] else "no"] for n, v in result["clock_line"].items()])
        lines += ["**Reading** (rules fixed before the run, report 5.32):", ""] + [f"- {f['text']}" for f in result["factors"]]
        lines += [f"- The long alternating run: {result['long_run']}", ""]
    for name, why in (record.get("dropped") or {}).items():
        lines += [f"Condition {name} was given up: {why}", ""]
    if record.get("stopped"):
        lines += [f"Stopped early: {record['stopped']}", ""]
    return "\n".join(lines)
