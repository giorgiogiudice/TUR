#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Which Rust components the `rust` workflow checks, as a JSON list.

    scripts/dev/rust_components.py [--event EVENT] [--base REV | --changed-file-list FILE]

A component is a directory whose Cargo.toml declares its own `[workspace]`
(AGENTS.md, "Layout"). For any event but `pull_request` every component is
checked. For a pull request:

- a component is checked when a changed file is inside its directory;
- so is every component that depends on a checked one through a Cargo
  `path =` dependency, directly or through others;
- so is a component whose tests read files of another one (READS below)
  when those files changed (not the components that depend on it);
- every component is checked when a changed file that the workflow's
  `paths:` filter matches lies outside every component (shared crates that
  are not components, schemas, the catalogue, the toolchain, the workflow,
  this script, the documents the tests read), and when the changed files
  cannot be found or none are listed (the workflow started, so something
  it watches changed);
- no component is checked when no such file changed (documents only, say).

The changed files come from `git diff --name-only REV HEAD` (--base), or one
per line from a file (--changed-file-list, `-` for standard input). The
`paths:` filter is read from the pull_request trigger of
.github/workflows/rust.yml (--workflow). Python's standard library only.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import subprocess
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
DEPENDENCY_TABLES = ("dependencies", "dev-dependencies", "build-dependencies")

# Files of one component that another component's tests read, which no
# Cargo dependency shows: directory -> the components that read it. Found by
# searching the Rust sources for paths into other components (December 2026).
READS = {
    # services/tur-pax/src/settings.rs: the local preset against the catalogue.
    "services/tur-ai-local/catalogue": ["services/tur-pax"],
}


def components(root: pathlib.Path) -> list[str]:
    """Directories, relative to root, whose Cargo.toml declares a workspace.
    Git's list of files is used when there is one, so that build output and
    untracked copies are not taken for components."""
    try:
        listed = subprocess.run(["git", "-C", str(root), "ls-files", "*Cargo.toml"],
                                check=True, capture_output=True, text=True).stdout.split()
    except (OSError, subprocess.CalledProcessError):
        listed = []
    if not listed:  # not a git checkout (the tests)
        listed = [p.relative_to(root).as_posix() for p in root.rglob("Cargo.toml")
                  if "target" not in p.relative_to(root).parts]
    found = []
    for name in listed:
        text = (root / name).read_text(encoding="utf-8")
        if re.search(r"^\[workspace\]", text, re.MULTILINE):
            found.append(str(pathlib.PurePosixPath(name).parent))
    return sorted(found)


def _path_dependencies(manifest: dict) -> list[str]:
    """Every `path` of a dependency in a parsed Cargo.toml."""
    tables = [manifest.get(kind, {}) for kind in DEPENDENCY_TABLES]
    for target in manifest.get("target", {}).values():
        tables += [target.get(kind, {}) for kind in DEPENDENCY_TABLES]
    tables.append(manifest.get("workspace", {}).get("dependencies", {}))
    tables += list(manifest.get("patch", {}).values())
    return [spec["path"] for table in tables for spec in table.values()
            if isinstance(spec, dict) and isinstance(spec.get("path"), str)]


def _manifests(root: pathlib.Path, component: str) -> list[pathlib.Path]:
    """The component's Cargo.toml and those of its workspace members."""
    top = root / component / "Cargo.toml"
    found = [top]
    members = tomllib.loads(top.read_text(encoding="utf-8")).get("workspace", {}).get("members", [])
    for pattern in members:
        for member in sorted((root / component).glob(pattern)):
            if (member / "Cargo.toml").is_file() and member / "Cargo.toml" not in found:
                found.append(member / "Cargo.toml")
    return found


def owner(path: str, dirs: list[str]) -> str | None:
    """The component directory that holds path (the deepest), or None."""
    held = [d for d in dirs if path == d or path.startswith(d + "/")]
    return max(held, key=len) if held else None


def dependencies(root: pathlib.Path, dirs: list[str]) -> dict[str, set[str]]:
    """Component -> the other components it depends on by path."""
    resolved_root = root.resolve()
    graph: dict[str, set[str]] = {d: set() for d in dirs}
    for component in dirs:
        for manifest in _manifests(root, component):
            text = manifest.read_text(encoding="utf-8")
            for dep in _path_dependencies(tomllib.loads(text)):
                target = (manifest.parent / dep).resolve()
                try:
                    relative = target.relative_to(resolved_root).as_posix()
                except ValueError:
                    continue  # outside the repository
                held = owner(relative, dirs)
                if held and held != component:
                    graph[component].add(held)
    return graph


def workflow_paths(workflow: pathlib.Path) -> list[str] | None:
    """The patterns of `on: pull_request: paths:` in a workflow file, read
    line by line (the standard library has no YAML reader). None when the
    list is not found."""
    try:
        lines = workflow.read_text(encoding="utf-8").splitlines()
    except OSError:
        return None
    patterns: list[str] = []
    state, list_indent = "top", 0
    for line in lines:
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        indent = len(line) - len(line.lstrip(" "))
        if state == "top":
            if indent == 0 and stripped in ("on:", '"on":', "'on':"):
                state = "on"
        elif indent == 0:
            break
        elif state == "on" and indent == 2 and stripped == "pull_request:":
            state = "trigger"
        elif state == "trigger" and indent <= 2:
            break
        elif state == "trigger" and stripped == "paths:":
            state, list_indent = "paths", indent
        elif state == "paths":
            if indent <= list_indent:
                break
            item = re.fullmatch(r"-\s+(['\"]?)(.+?)\1", stripped)
            if not item:
                return None
            patterns.append(item.group(2))
    return patterns or None


def _pattern_regex(pattern: str) -> re.Pattern:
    """GitHub's filter patterns: `**` any characters, `*` any but `/`, `?`
    one character but `/`."""
    out, i = "", 0
    while i < len(pattern):
        if pattern.startswith("**/", i):
            out, i = out + "(?:.*/)?", i + 3
        elif pattern.startswith("**", i):
            out, i = out + ".*", i + 2
        elif pattern[i] == "*":
            out, i = out + "[^/]*", i + 1
        elif pattern[i] == "?":
            out, i = out + "[^/]", i + 1
        else:
            out, i = out + re.escape(pattern[i]), i + 1
    return re.compile(out + r"\Z")


def matched(path: str, patterns: list[str]) -> bool:
    """Whether the filter matches path; a later `!pattern` excludes."""
    result = False
    for pattern in patterns:
        negated = pattern.startswith("!")
        if _pattern_regex(pattern[1:] if negated else pattern).match(path):
            result = not negated
    return result


def select(dirs: list[str], graph: dict[str, set[str]], changed: list[str] | None,
           patterns: list[str] | None) -> list[str]:
    """The components to check for a pull request that changed these files
    (None: not known)."""
    if not changed or patterns is None:
        return list(dirs)
    chosen: set[str] = set()
    readers: set[str] = set()
    for path in changed:
        held = owner(path, dirs)
        if held:
            chosen.add(held)
            for directory, names in READS.items():
                if path.startswith(directory + "/"):
                    readers.update(r for r in names if r in dirs)
        elif matched(path, patterns):
            return list(dirs)
    dependents: dict[str, set[str]] = {d: set() for d in dirs}
    for component, needed in graph.items():
        for other in needed:
            dependents[other].add(component)
    queue = list(chosen)
    while queue:
        for user in dependents[queue.pop()]:
            if user not in chosen:
                chosen.add(user)
                queue.append(user)
    # A reader's own code did not change: those that depend on it need not run.
    return sorted(chosen | readers)


def changed_files(root: pathlib.Path, base: str | None, listing: str | None) -> list[str] | None:
    """The changed files, or None when they cannot be found."""
    try:
        if listing is not None:
            text = sys.stdin.read() if listing == "-" else pathlib.Path(listing).read_text(encoding="utf-8")
        elif base:
            text = subprocess.run(["git", "-C", str(root), "diff", "--name-only", base, "HEAD"],
                                  check=True, capture_output=True, text=True).stdout
        else:
            return None
    except (OSError, subprocess.CalledProcessError) as err:
        print(f"the changed files could not be found ({err}): every component", file=sys.stderr)
        return None
    return [line.strip() for line in text.splitlines() if line.strip()]


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--root", type=pathlib.Path, default=ROOT, help="the repository (default: this one)")
    ap.add_argument("--event", default="pull_request", help="the workflow's event (default: pull_request)")
    source = ap.add_mutually_exclusive_group()
    source.add_argument("--base", help="pull request: the base commit to compare HEAD with")
    source.add_argument("--changed-file-list", metavar="FILE", help="pull request: changed files, one per line ('-': stdin)")
    ap.add_argument("--workflow", type=pathlib.Path, help="the workflow whose paths: filter counts "
                                                          "(default: .github/workflows/rust.yml under --root)")
    args = ap.parse_args(argv)
    root = args.root
    dirs = components(root)
    if args.event != "pull_request":
        print(json.dumps(dirs))
        return 0
    changed = changed_files(root, args.base, args.changed_file_list)
    patterns = workflow_paths(args.workflow or root / ".github/workflows/rust.yml")
    if patterns is None:
        print("the workflow's paths: filter could not be read: every component", file=sys.stderr)
    if changed is not None:
        print(f"{len(changed)} changed file(s)", file=sys.stderr)
    print(json.dumps(select(dirs, dependencies(root, dirs), changed, patterns)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
