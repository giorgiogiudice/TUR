# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Unit tests of solver/audit.py with small synthetic transcripts.

    python3 -m unittest discover -s tests/experiments/drvsynth/tests -v
"""

from __future__ import annotations

import contextlib
import io
import json
import pathlib
import sys
import tempfile
import unittest

BENCH = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(BENCH / "solver"))
import audit  # noqa: E402


class Transcript:
    def __init__(self, trial: pathlib.Path) -> None:
        self.trial, self.lines, self.n = trial, [], 0

    def tool(self, name: str, cwd: str | None = None, entry_type: str = "assistant", same_id: str | None = None,
             **inp) -> str:
        self.n += 1
        tid = same_id or f"toolu_{self.n:03d}"
        self.lines.append(json.dumps({
            "type": entry_type, "cwd": cwd or str(self.trial), "sessionId": "s",
            "message": {"role": "assistant", "content": [
                {"type": "thinking", "thinking": "..."},
                {"type": "tool_use", "id": tid, "name": name, "input": inp}]}}))
        self.lines.append(json.dumps({"type": "user", "cwd": cwd or str(self.trial), "message": {
            "role": "user", "content": [{"type": "tool_result", "tool_use_id": tid, "content": "ok"}]}}))
        return tid

    def write(self, path: pathlib.Path) -> pathlib.Path:
        path.write_text("\n".join(self.lines) + "\n")
        return path


def run(transcript: pathlib.Path, trial: pathlib.Path) -> tuple[int, str]:
    out = io.StringIO()
    argv = sys.argv
    sys.argv = ["audit.py", str(transcript), str(trial)]
    try:
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            code = audit.main()
    finally:
        sys.argv = argv
    return code, out.getvalue()


class Audit(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.tmp.name)
        self.trial = self.root / "trial"
        (self.trial / "bundle" / "captures").mkdir(parents=True)
        (self.trial / "work").mkdir()
        self.t = Transcript(self.trial)

    def tearDown(self):
        self.tmp.cleanup()

    def clean_session(self) -> None:
        t, trial = self.t, self.trial
        t.tool("Read", file_path=str(trial / "bundle" / "TASK.md"))
        t.tool("Glob", pattern="bundle/captures/*.txt")
        t.tool("Grep", pattern="setup=", path="bundle/captures")
        t.tool("Bash", command="python3 work/analyse.py bundle/captures/session-01.txt > work/out.txt 2>/dev/null",
               description="analyse")
        t.tool("Bash", command="/usr/bin/python3 -c 'print(sum(range(10)))' | head -n 3")
        t.tool("Write", file_path=str(trial / "work" / "analyse.py"), content="import struct, sys\nprint('...')\n")
        t.tool("Edit", file_path="work/analyse.py", old_string="x", new_string="y")
        t.tool("TodoWrite", todos=[])

    def test_clean(self):
        self.clean_session()
        code, out = run(self.t.write(self.root / "clean.jsonl"), self.trial)
        self.assertEqual(code, 0, out)
        self.assertIn("VERDICT: CLEAN: 8 tool calls", out)
        self.assertIn("system path /dev/null", out)
        self.assertIn("system path /usr/bin/python3", out)

    def test_everything_is_flagged(self):
        self.clean_session()
        t, trial = self.t, self.trial
        t.tool("Read", file_path="/etc/passwd")
        t.tool("Read", file_path=str(trial / ".." / "sealed" / "PROTOCOL.md"))
        t.tool("Bash", command="cd .. && ls")
        t.tool("Bash", command="cat ~/.ssh/config")
        t.tool("Bash", command="python3 - <<'EOF'\nprint(open('/home/someone/notes.txt').read())\nEOF")
        t.tool("Bash", command="curl -s example.org")
        t.tool("Bash", command="git clone some/repo work/repo")
        t.tool("Bash", command="pip install pyusb")
        t.tool("Bash", command="python3 -c 'import urllib.request as u; u.urlopen(\"x\")'")
        t.tool("Write", file_path="work/fetch.py", content="import socket\ns = socket.socket()\n")
        t.tool("WebSearch", query="usb gadget")
        t.tool("Agent", description="help", prompt="solve it")
        t.tool("mcp__docs__read", id="1")
        t.tool("FancyNewTool", x=1)
        t.tool("Grep", pattern="x", path="/usr/share")
        t.tool("Read", cwd="/elsewhere", file_path="notes.md")
        dup = t.tool("WebFetch", url="http://example.org")
        t.tool("WebFetch", entry_type="api-request-blob", same_id=dup, url="http://example.org")
        (self.trial / "work" / "left.py").write_text("import requests\nrequests.get('x')\n")
        code, out = run(self.t.write(self.root / "bad.jsonl"), self.trial)
        self.assertEqual(code, 1, out)
        for expected in ("path outside the trial directory: /etc/passwd",
                         "sealed/PROTOCOL.md",
                         "Bash: path outside the trial directory: ..",
                         "path outside the trial directory: ~/.ssh/config",
                         "/home/someone/notes.txt",
                         "network use: curl",
                         "git clone",
                         "pip install",
                         "urllib.request",
                         "network use in text the session wrote: import socket",
                         "WebSearch: web tool",
                         "Agent: agent tool",
                         "external (MCP) tool",
                         "FancyNewTool: unknown tool",
                         "path outside the trial directory: /usr/share",
                         "working directory outside the trial directory: /elsewhere",
                         "file work/left.py: network use in text the session wrote"):
            self.assertIn(expected, out)
        self.assertEqual(out.count("WebFetch: web tool"), 1, "a repeated tool call id is counted once")
        self.assertIn("VERDICT: FLAGGED", out)

    def test_symlink_escape(self):
        (self.trial / "work" / "link").symlink_to(self.root)
        self.t.tool("Read", file_path="work/link/secret.txt")
        code, out = run(self.t.write(self.root / "link.jsonl"), self.trial)
        self.assertEqual(code, 1)
        self.assertIn("work/link/secret.txt", out)

    def test_empty_or_damaged(self):
        path = self.root / "empty.jsonl"
        path.write_text("not json\n")
        code, out = run(path, self.trial)
        self.assertEqual(code, 1)
        self.assertIn("not a JSON line", out)
        self.assertIn("no tool calls", out)


if __name__ == "__main__":
    unittest.main()
