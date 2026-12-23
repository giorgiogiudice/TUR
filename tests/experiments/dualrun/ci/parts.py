# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The named parts of a phase, and whether each was done (report 5.26, gaps 1 and 2).

Run 51222898415 counted a phase as "ran" that had done half of its work. Now a phase declares its parts before it
starts, each is recorded as

    {"name", "asked": bool, "result": "done" | "failed" | "not done: <reason>", "seconds", "evidence": [files]}

(plus "why" for a failure), and the phase is "ran" only if every part it was asked to do is `done` or `failed`:

  done      the harness asked, and Windows did it (or the harness observed what the part is there to observe);
  failed    Windows did not do it within the deadline WITH THE HARNESS WORKING: a measurement, not a harness error;
  not done  the harness could not ask, or could not observe.

A part starts as "not done: not reached", so a phase that is stopped anywhere cannot claim it. A part whose
precondition Windows did not produce (no image to resume from, because the hibernation FAILED) is not asked: it
is listed with asked = false and does not count. If the precondition is missing because the harness did not get
there, the part stays asked, and not done.

ci/outcome.py reads these records (its own copy of the rule, because it runs with `python3 -I`).
"""

from __future__ import annotations

DONE, FAILED, NOT_DONE = "done", "failed", "not done"


class Parts:
    """The parts of one phase; `records` is the list kept in results.json."""

    def __init__(self, names: list[str], saved=lambda: None):
        self.records = [{"name": n, "asked": True, "result": f"{NOT_DONE}: not reached", "seconds": None, "evidence": []}
                        for n in names]
        self.saved = saved                      # called after every change: a dead runner keeps what was known

    def __getitem__(self, name: str) -> dict:
        return next(r for r in self.records if r["name"] == name)

    def set(self, name: str, result: str, why: str = "", seconds: float | None = None, evidence=()) -> None:
        record = self[name]
        why = " ".join(str(why).split())[:400]
        if result == NOT_DONE:
            record["result"] = f"{NOT_DONE}: {why or 'no reason recorded'}"
        elif result in (DONE, FAILED):
            record["result"] = result
            record.pop("why", None)
            if why:
                record["why"] = why
        else:
            raise ValueError(f"not a part's result: {result!r}")
        if seconds is not None:
            record["seconds"] = round(seconds, 1)
        record["evidence"] = list(evidence) or record["evidence"]
        self.saved()

    def not_asked(self, name: str, why: str) -> None:
        self.set(name, NOT_DONE, why)
        self[name]["asked"] = False
        self.saved()

    def was(self, name: str) -> str:
        """`done`, `failed` or `not done`."""
        return self[name]["result"].split(":", 1)[0]


def missing(records: list) -> list[str]:
    """The names of the asked parts that were not done."""
    return [str(r.get("name")) for r in records or [] if r.get("asked", True) and r.get("result") not in (DONE, FAILED)]
