#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Compare the downloaded medium and the licence text inside it with what the owner accepted.

    medium.py licence TERMS.json ACCEPTED.json OUT.json   exit 1 unless every licence text found
                                                          in the medium is the accepted one
    medium.py iso MEDIA.json ACCEPTED.json                record only: Microsoft refreshes the
                                                          build, so another ISO is not a failure

ACCEPTED.json is ci/accepted-medium.json (tracked). A value there is either the full
SHA-256 (64 hex digits) or, until the full one is filled in, the abbreviated form the
report quotes, "first…last" (14 to 16 of the 64 digits, which an accidental change
cannot match). The comparison records which form was used.
"""

from __future__ import annotations

import json
import pathlib
import re
import sys

FULL = re.compile(r"[0-9a-f]{64}")
SHORT = re.compile(r"([0-9a-f]{6,})(?:…|\.\.\.)([0-9a-f]{6,})")    # … is "…"


def same(actual: str | None, accepted: str | None) -> tuple[bool | None, str]:
    """(matches, form): matches is None when the accepted value is unusable."""
    actual = (actual or "").strip().lower()
    accepted = (accepted or "").strip().lower()
    if FULL.fullmatch(accepted):
        return actual == accepted, "full"
    short = SHORT.fullmatch(accepted)
    if short:
        return (bool(FULL.fullmatch(actual)) and actual.startswith(short.group(1))
                and actual.endswith(short.group(2))), "abbreviated (first and last digits)"
    return None, "unusable"


def licence(terms_path: pathlib.Path, accepted_path: pathlib.Path, out_path: pathlib.Path) -> int:
    terms = json.loads(terms_path.read_text())
    accepted = json.loads(accepted_path.read_text())["licence_sha256"]
    texts = terms.get("licences") or []
    rows = []
    for record in texts:
        match, form = same(record.get("sha256"), accepted)
        rows.append({"path_in_image": record.get("path_in_image"), "sha256": record.get("sha256"),
                     "matches": match, "compared_as": form})
    ok = bool(rows) and all(row["matches"] for row in rows)
    result = {"ok": ok, "accepted_licence_sha256": accepted, "texts": rows,
              "terms_error": terms.get("error")}
    out_path.write_text(json.dumps(result, indent=1) + "\n")
    print("## The licence text in this medium\n")
    if ok:
        print(f"The same text the owner accepted (SHA-256 {rows[0]['sha256']}; compared {rows[0]['compared_as']}; "
              f"{len(rows)} copies).\n")
        return 0
    if not rows:
        print(f"**Stopped:** no licence text was found in the medium ({terms.get('error')}); "
              "the terms cannot be shown to be the accepted ones.\n")
    elif any(row["matches"] is None for row in rows):
        print(f"**Stopped:** the accepted value in ci/accepted-medium.json is not a SHA-256: {accepted!r}.\n")
    else:
        print("**Stopped: the licence text differs from the one the owner accepted** "
              f"(accepted {accepted}; found {sorted({row['sha256'] for row in rows})}). Run stage `terms`, "
              "have the new text read and accepted, then update ci/accepted-medium.json.\n")
    return 1


def iso(media_path: pathlib.Path, accepted_path: pathlib.Path) -> int:
    media = json.loads(media_path.read_text())
    accepted = json.loads(accepted_path.read_text()).get("iso_sha256")
    match, form = same(media.get("sha256"), accepted)
    media["accepted_iso_sha256"] = accepted
    media["same_iso_as_accepted"] = match
    media["iso_compared_as"] = form
    media_path.write_text(json.dumps(media, indent=2) + "\n")
    if match is False:
        print(f"note: this ISO ({media.get('sha256')}) is not the one the terms were read from ({accepted}); "
              "Microsoft refreshes the build. Recorded, not a failure: the licence text is compared next.")
    return 0


def main() -> int:
    if len(sys.argv) == 5 and sys.argv[1] == "licence":
        return licence(*map(pathlib.Path, sys.argv[2:5]))
    if len(sys.argv) == 4 and sys.argv[1] == "iso":
        return iso(*map(pathlib.Path, sys.argv[2:4]))
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
