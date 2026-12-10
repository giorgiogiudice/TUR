# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""One user action of a capture session. A device's session script (named
by its manifest, kept with its sealed material) builds its SESSIONS list
from these; bench/sessions.py runs them."""

from __future__ import annotations

from dataclasses import dataclass, field


@dataclass
class Step:
    say: str                      # what the user did, in user terms
    args: list[str]               # the Windows program's arguments
    expect: list[str] | None = None   # the program's output; None: checked by `check`
    world: dict | None = None     # the room before the action (never shown)
    state: dict | None = None     # the device's state afterwards (user-level)
    events: list = field(default_factory=list)  # (seconds after listening, what, say)
    image: list[str] | None = None
    exit: int = 0
    check: object = None          # callable(lines, state) -> (ok, detail)
