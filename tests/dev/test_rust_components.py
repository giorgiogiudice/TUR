# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of scripts/dev/rust_components.py: which components the rust
workflow checks for a pull request.

    python3 -m unittest discover -s tests/dev -v
"""

from __future__ import annotations

import contextlib
import io
import json
import pathlib
import sys
import tempfile
import textwrap
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT / "scripts" / "dev"))

import rust_components  # noqa: E402

WORKFLOW = """\
name: rust
on:
  push:
    branches: [main]
    paths:
      - "crates/**"
  pull_request:
    paths:
      - "crates/**"
      - "services/**"
      - "schemas/**"
      # a comment between the patterns
      - "docs/architecture/device-manager.md"
      - "rust-toolchain.toml"
      - ".github/workflows/rust.yml"
  workflow_dispatch:
jobs: {}
"""


def manifest(name: str, deps: dict[str, str] | None = None, dev: dict[str, str] | None = None,
             members: list[str] | None = None, workspace: bool = True) -> str:
    text = f'[package]\nname = "{name}"\nversion = "0.1.0"\n\n[lib]\npath = "src/lib.rs"\n'
    if workspace:
        text += "\n[workspace]\n" + (f"members = {json.dumps(members)}\n" if members else "")
    for table, entries in (("dependencies", deps), ("dev-dependencies", dev)):
        if entries:
            text += f"\n[{table}]\n" + "".join(f'{k} = {{ path = "{v}" }}\n' for k, v in entries.items())
    return text


class Tree:
    """A small repository: tur-core (shared, a component), tur-pax (uses
    tur-core), tur-storage and tur-apps (use tur-pax), tur-leaf (uses
    nothing), and tur-multi, whose workspace member uses tur-pax."""

    def __init__(self) -> None:
        self._dir = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self._dir.name)
        self.write(".github/workflows/rust.yml", WORKFLOW)
        self.write("crates/tur-core/Cargo.toml", manifest("tur-core"))
        self.write("services/tur-pax/Cargo.toml", manifest("tur-pax", {"tur-core": "../../crates/tur-core"}))
        self.write("services/tur-storage/Cargo.toml",
                   manifest("tur-storage", {"tur-core": "../../crates/tur-core"}, dev={"tur-pax": "../tur-pax"}))
        self.write("services/tur-apps/Cargo.toml", manifest("tur-apps", {"tur-pax": "../tur-pax"}))
        self.write("services/tur-leaf/Cargo.toml", manifest("tur-leaf"))
        self.write("services/tur-multi/Cargo.toml", manifest("tur-multi", members=["parts/*"]))
        self.write("services/tur-multi/parts/one/Cargo.toml",
                   manifest("one", {"tur-pax": "../../../tur-pax"}, workspace=False))

    def write(self, name: str, text: str) -> None:
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def run(self, *args: str, changed: list[str] | None = None) -> list[str]:
        argv = ["--root", str(self.root), *args]
        if changed is not None:
            self.write("changed.txt", "".join(f"{c}\n" for c in changed))
            argv += ["--changed-file-list", str(self.root / "changed.txt")]
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            code = rust_components.main(argv)
        if code != 0:
            raise AssertionError(f"exit status {code}")
        return json.loads(out.getvalue())

    def close(self) -> None:
        self._dir.cleanup()


ALL = ["crates/tur-core", "services/tur-apps", "services/tur-leaf", "services/tur-multi",
       "services/tur-pax", "services/tur-storage"]


class Selection(unittest.TestCase):
    def setUp(self) -> None:
        self.tree = Tree()
        self.addCleanup(self.tree.close)

    def test_components_are_the_directories_with_a_workspace(self):
        self.assertEqual(rust_components.components(self.tree.root), ALL)

    def test_a_change_inside_a_leaf_component_checks_only_it(self):
        self.assertEqual(self.tree.run(changed=["services/tur-leaf/src/lib.rs"]), ["services/tur-leaf"])

    def test_a_change_in_a_component_others_depend_on_checks_them_too(self):
        # tur-storage through a dev-dependency, tur-multi through its member.
        self.assertEqual(self.tree.run(changed=["services/tur-pax/src/main.rs"]),
                         ["services/tur-apps", "services/tur-multi", "services/tur-pax", "services/tur-storage"])

    def test_dependents_are_followed_transitively(self):
        self.assertEqual(self.tree.run(changed=["crates/tur-core/src/lib.rs"]),
                         ["crates/tur-core", "services/tur-apps", "services/tur-multi", "services/tur-pax",
                          "services/tur-storage"])

    def test_files_another_component_reads_check_the_reader(self):
        self.tree.write("services/tur-ai-local/Cargo.toml", manifest("tur-ai-local", {"tur-pax": "../tur-pax"}))
        self.assertEqual(self.tree.run(changed=["services/tur-ai-local/catalogue/qwen3-4b.toml"]),
                         ["services/tur-ai-local", "services/tur-pax"])
        self.assertEqual(self.tree.run(changed=["services/tur-ai-local/src/lib.rs"]), ["services/tur-ai-local"])

    def test_a_change_in_a_workspace_member_checks_its_component(self):
        self.assertEqual(self.tree.run(changed=["services/tur-multi/parts/one/src/lib.rs"]),
                         ["services/tur-multi"])

    def test_a_watched_change_outside_every_component_checks_all(self):
        for shared in ("schemas/x.schema.json", "rust-toolchain.toml", ".github/workflows/rust.yml",
                       "docs/architecture/device-manager.md", "crates/not-a-component/src/lib.rs"):
            with self.subTest(shared=shared):
                self.assertEqual(self.tree.run(changed=["services/tur-leaf/src/lib.rs", shared]), ALL)

    def test_documents_only_check_nothing(self):
        self.assertEqual(self.tree.run(changed=["docs/pending.md", "docs/architecture/storage.md",
                                                "AGENTS.md"]), [])

    def test_unwatched_files_beside_a_component_change_add_nothing(self):
        self.assertEqual(self.tree.run(changed=["image/Containerfile", "services/tur-leaf/Cargo.toml"]),
                         ["services/tur-leaf"])

    def test_a_diff_that_cannot_be_computed_checks_all(self):
        missing = str(self.tree.root / "no-such-list.txt")
        self.assertEqual(self.tree.run("--changed-file-list", missing), ALL)
        self.assertEqual(self.tree.run("--base", "0" * 40), ALL)  # not a git repository
        self.assertEqual(self.tree.run(), ALL)  # nothing to compare with
        self.assertEqual(self.tree.run(changed=[]), ALL)  # an empty diff is not believed

    def test_an_unreadable_paths_filter_checks_all(self):
        self.tree.write(".github/workflows/rust.yml", "name: rust\non:\n  workflow_dispatch:\n")
        self.assertEqual(self.tree.run(changed=["docs/pending.md"]), ALL)

    def test_other_events_check_all(self):
        for event in ("push", "workflow_dispatch"):
            with self.subTest(event=event):
                self.assertEqual(self.tree.run("--event", event, changed=["docs/pending.md"]), ALL)


class Patterns(unittest.TestCase):
    def test_github_filter_patterns(self):
        cases = [
            ("crates/**", "crates/tur-core/src/lib.rs", True),
            ("crates/**", "crates", False),
            ("scripts/*.py", "scripts/build.py", True),
            ("scripts/*.py", "scripts/dev/ci.py", False),
            ("**/*.lock", "image/base.lock", True),
            ("**/*.lock", "base.lock", True),
            ("schemas/heal-*.json", "schemas/heal-catalogue.json", True),
            ("rust-toolchain.toml", "rust-toolchain.toml.bak", False),
        ]
        for pattern, path, want in cases:
            with self.subTest(pattern=pattern, path=path):
                self.assertEqual(rust_components.matched(path, [pattern]), want)
        self.assertFalse(rust_components.matched("a/Cargo.lock", ["**/*.lock", "!**/Cargo.lock"]))

    def test_the_real_workflow_is_read(self):
        patterns = rust_components.workflow_paths(ROOT / ".github/workflows/rust.yml")
        self.assertIsNotNone(patterns)
        self.assertIn(".github/workflows/rust.yml", patterns)
        self.assertIn("scripts/dev/rust_components.py", patterns)
        self.assertNotIn("docs/architecture/**", patterns)

    def test_the_example_workflow_is_read(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "rust.yml"
            path.write_text(textwrap.dedent(WORKFLOW), encoding="utf-8")
            self.assertEqual(rust_components.workflow_paths(path),
                             ["crates/**", "services/**", "schemas/**", "docs/architecture/device-manager.md",
                              "rust-toolchain.toml", ".github/workflows/rust.yml"])


if __name__ == "__main__":
    unittest.main()
