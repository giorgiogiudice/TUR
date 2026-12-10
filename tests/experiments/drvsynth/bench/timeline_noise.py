#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Imprecise timelines: what a person noting a session by hand would write,
simulated from a fixed seed (the device manifest's timeline_noise_seed).

  timeline_noise.py CAPTURES_DIR --seed N [--exact-out DIR] [--drop 0.15] [--step 1]

For every session-NN.timeline.json in CAPTURES_DIR (rewritten in place,
with its .timeline.md):

  - times are rounded to STEP seconds: an action's start down and its end
    up, so its traffic stays inside the interval; a single-time event to
    the nearest step;
  - single-time events ("the room warmed up", a button press) are each
    left out with probability DROP; actions are never left out;
  - the wording of what the user did varies (a few generic verbs swapped,
    a "then" here and there, an aside in brackets sometimes left out).

What the program printed and the pictures are never changed: they are the
command-line contract. The exact timelines are copied to --exact-out
first (the sealed evidence). The same seed and input give the same output.
"""

from __future__ import annotations

import argparse
import json
import math
import pathlib
import random
import re
import shutil
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import timeline  # noqa: E402
import usbmon  # noqa: E402

VERBS = [
    ("asked for ", ["asked for ", "checked ", "looked up "]),
    ("asked which ", ["asked which ", "checked which "]),
    ("set the ", ["set the ", "changed the "]),
    ("switched ", ["switched ", "changed "]),
    ("read ", ["read ", "checked "]),
    ("showed ", ["showed ", "put "]),
    ("watched ", ["watched ", "kept an eye on "]),
    ("stored ", ["stored ", "saved "]),
    ("deleted ", ["deleted ", "removed "]),
    ("listed ", ["listed ", "looked at "]),
    ("cleared ", ["cleared ", "wiped "]),
]
LEADS = ["", "", "", "then ", "next, "]
ASIDE = re.compile(r"\s*\([^()]*\)$")


def vary(text: str, rng: random.Random, first: bool) -> str:
    for prefix, choices in VERBS:
        if text.startswith(prefix):
            text = rng.choice(choices) + text[len(prefix):]
            break
    if ASIDE.search(text) and rng.random() < 0.25:
        text = ASIDE.sub("", text)
    return text if first else rng.choice(LEADS) + text


def _whole(x: float):
    return int(x) if float(x).is_integer() else x


def blur(doc: dict, rng: random.Random, drop: float, step: float) -> dict:
    entries, first = [], True
    for e in doc["entries"]:
        if "at" in e:
            if rng.random() < drop:
                continue
            entries.append({**e, "at": _whole(round(e["at"] / step) * step)})
            continue
        new = dict(e)
        new["from"] = _whole(math.floor(e["from"] / step) * step)
        new["to"] = _whole(math.ceil(e["to"] / step) * step)
        new["did"] = vary(e["did"], rng, first)
        first = False
        entries.append(new)
    return {**doc, "clock": "seconds since the capture started, approximate", "approximate": True,
            "entries": entries}


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("captures")
    ap.add_argument("--seed", type=int, required=True)
    ap.add_argument("--exact-out")
    ap.add_argument("--drop", type=float, default=0.15)
    ap.add_argument("--step", type=float, default=1.0)
    args = ap.parse_args()
    captures = pathlib.Path(args.captures)
    files = sorted(captures.glob("session-*.timeline.json"))
    if not files:
        print(f"timeline noise: no timelines in {captures}", file=sys.stderr)
        return 2
    if args.exact_out:
        out = pathlib.Path(args.exact_out)
        out.mkdir(parents=True, exist_ok=True)
        for path in files:
            for f in (path, path.with_suffix(".md")):
                if f.exists():
                    shutil.copy2(f, out / f.name)
    dropped = 0
    for path in files:
        doc = json.loads(path.read_text())
        rng = random.Random(f"{args.seed}:{path.name}")
        noisy = blur(doc, rng, args.drop, args.step)
        dropped += len(doc["entries"]) - len(noisy["entries"])
        packets = sum(1 for _ in usbmon.read_pcapng(str(captures / doc["capture"])))
        path.write_text(json.dumps(noisy, indent=2) + "\n")
        path.with_suffix(".md").write_text(timeline.markdown(noisy, packets, []))
    print(f"timeline noise: {len(files)} timelines made approximate, {dropped} events left out")
    return 0


if __name__ == "__main__":
    sys.exit(main())
