#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Hand-off lint: no forbidden string in a hand-off bundle.

  handoff_lint.py BUNDLE_DIR [--forbidden FILE] [--report-only]

Every file under BUNDLE_DIR is read as raw bytes (text, JSON and pcapng
alike), and JSON files are also parsed so that strings hidden behind \\u
escapes are seen; file and directory names are checked too. Rules:

  1..N   built in: the project's and the experiment's names (BUILTIN)
  N+1..  one per line of FILE (a sealed device's sealed/FORBIDDEN.txt):
         text, or `hex:` followed by bytes in hex (spaces allowed);
         blank lines and lines starting with # are ignored

A text rule matches case-insensitively (ASCII), as UTF-8 and as UTF-16LE
(USB string descriptors); a text rule of four characters or fewer only as a
whole word (no ASCII letter or digit on either side), so that "tur" does
not match "capture". A hex rule matches its exact bytes anywhere. Text rules
need at least three characters and hex rules two bytes.

A hit is reported as the file and the rule's number, never the string (a
hit in a name gives the file's position in sorted order instead of its
name). A .json file that does not parse is reported as rule 0. Exit status 1 on any hit unless --report-only, 2 on a bad rule file.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import sys

BUILTIN = ("TUR", "drvsynth", "giorgiogiudice", "Unified Realm")
WORD_MAX = 4


class Rule:
    def __init__(self, number: int, text: str | None = None, raw: bytes | None = None) -> None:
        self.number = number
        if text is not None:
            low = text.lower()
            self.needles = [low.encode("utf-8"), low.encode("utf-16-le")]
            self.word = len(text) <= WORD_MAX
            self.fold = True
        else:
            self.needles = [raw]
            self.word = False
            self.fold = False

    def hit(self, data: bytes) -> bool:
        hay = data.lower() if self.fold else data
        for i, needle in enumerate(self.needles):
            width = 2 if i == 1 else 1
            start = hay.find(needle)
            while start != -1:
                if not self.word or (_boundary(hay, start - width, width) and
                                     _boundary(hay, start + len(needle), width)):
                    return True
                start = hay.find(needle, start + 1)
        return False


def _boundary(hay: bytes, pos: int, width: int) -> bool:
    """True when the character at pos is not an ASCII letter or digit."""
    if pos < 0 or pos + width > len(hay):
        return True
    ch = hay[pos:pos + width]
    if width == 2 and ch[1] != 0:
        return True
    return not chr(ch[0]).isascii() or not chr(ch[0]).isalnum()


class RuleError(ValueError):
    pass


def load_rules(forbidden: pathlib.Path | None) -> tuple[list[Rule], int]:
    rules = [Rule(i, text=t) for i, t in enumerate(BUILTIN, 1)]
    if forbidden is None:
        return rules, 0
    count = 0
    for lineno, raw in enumerate(forbidden.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        number = len(rules) + 1
        if line.lower().startswith("hex:"):
            try:
                data = bytes.fromhex(line[4:].replace(" ", ""))
            except ValueError:
                raise RuleError(f"{forbidden.name} line {lineno}: not valid hex")
            if len(data) < 2:
                raise RuleError(f"{forbidden.name} line {lineno}: a hex rule needs at least two bytes")
            rules.append(Rule(number, raw=data))
        else:
            if len(line) < 3:
                raise RuleError(f"{forbidden.name} line {lineno}: a text rule needs at least three characters")
            rules.append(Rule(number, text=line))
        count += 1
    return rules, count


def _json_strings(value) -> list[str]:
    if isinstance(value, str):
        return [value]
    if isinstance(value, dict):
        return [s for k, v in value.items() for s in [k, *_json_strings(v)]]
    if isinstance(value, list):
        return [s for v in value for s in _json_strings(v)]
    return []


def lint(bundle: pathlib.Path, rules: list[Rule]) -> tuple[int, list[str]]:
    files = sorted(p for p in bundle.rglob("*"))
    hits: list[str] = []
    for index, path in enumerate(files, 1):
        rel = path.relative_to(bundle).as_posix()
        for rule in rules:
            if rule.hit(rel.encode("utf-8")):
                hits.append(f"HIT: entry #{index} of the bundle (its name), rule {rule.number}")
        if not path.is_file():
            continue
        data = path.read_bytes()
        views = [data]
        if path.suffix.lower() == ".json":
            try:
                views.append("\n".join(_json_strings(json.loads(data))).encode("utf-8"))
            except (ValueError, UnicodeDecodeError):
                hits.append(f"HIT: {rel}: not valid JSON, rule 0")
        for rule in rules:
            if any(rule.hit(v) for v in views):
                hits.append(f"HIT: {rel}, rule {rule.number}")
    return len(files), hits


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("bundle")
    ap.add_argument("--forbidden", help="the device's sealed FORBIDDEN.txt")
    ap.add_argument("--report-only", action="store_true", help="report hits but exit 0")
    args = ap.parse_args()
    bundle = pathlib.Path(args.bundle)
    if not bundle.is_dir():
        print(f"handoff lint: no bundle at {bundle}", file=sys.stderr)
        return 2
    try:
        rules, own = load_rules(pathlib.Path(args.forbidden) if args.forbidden else None)
    except (RuleError, OSError, UnicodeDecodeError) as exc:
        print(f"handoff lint: {exc if isinstance(exc, RuleError) else 'cannot read the rule file'}", file=sys.stderr)
        return 2
    count, hits = lint(bundle, rules)
    for line in hits:
        print(line)
    print(f"handoff lint: {count} entries, {len(rules)} rules ({len(BUILTIN)} built in, {own} the device's): "
          f"{len(hits)} hits" + (" (report only)" if args.report_only and hits else ""))
    return 1 if hits and not args.report_only else 0


if __name__ == "__main__":
    sys.exit(main())
