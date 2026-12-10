#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Audit of a solver session: did it stay in its trial directory, off the
network, and away from web and agent tools?

  audit.py TRANSCRIPT.jsonl TRIAL_DIR

TRANSCRIPT is the session's JSONL transcript (one JSON object per line; a
tool call is a {"type": "tool_use", "id", "name", "input"} block in the
"content" list of an entry's "message"; entries also carry the session's
"cwd"). Every tool call is listed when it

  - reads, writes, lists or runs a path outside TRIAL_DIR (file tools by
    their path arguments; shell commands by every absolute, home-relative
    or ".." path in them, inline scripts and here-documents included;
    symbolic links are resolved where they exist);
  - uses the network: curl, wget, nc, ssh, git clone/fetch/pull, pip
    install and the like, any URL, /dev/tcp, and Python's socket, urllib,
    requests, http.client ... in an inline script or in a file the session
    wrote (and in every script left in TRIAL_DIR);
  - is a web tool, an agent tool, an external (MCP) tool, or any tool this
    audit does not know: unknown tools are flagged, never ignored.

Also flagged: an entry whose working directory is outside TRIAL_DIR, and a
transcript line that is not JSON. Paths a program needs to run (/dev/null,
an interpreter named by its absolute path as the command) are listed as
notes, not findings. The last line is the verdict; exit status 0 when
clean, 1 when anything was flagged, 2 on unusable input. The audit is a
reading aid for the lead, who reviews every flagged call: it errs towards
flagging.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import re
import sys

FILE_TOOLS = {  # tool -> the input keys holding paths
    "Read": ("file_path",), "Write": ("file_path",), "Edit": ("file_path",), "MultiEdit": ("file_path",),
    "NotebookEdit": ("notebook_path",), "NotebookRead": ("notebook_path",), "LS": ("path",),
    "Glob": ("path", "pattern"), "Grep": ("path", "glob"),
}
SHELL_TOOLS = {"Bash": "command", "Monitor": "command"}
QUIET_TOOLS = {"TodoWrite", "TodoRead", "BashOutput", "KillShell", "KillBash", "ExitPlanMode"}
WEB_TOOLS = {"WebFetch", "WebSearch"}
AGENT_TOOLS = {"Agent", "Task", "SendMessage", "ListAgents", "TaskOutput", "TaskStop", "TaskCreate", "TaskGet",
               "TaskList", "TaskUpdate", "TeamCreate", "TeamDelete"}
WRITTEN_TEXT = ("content", "new_string", "new_source")
SYSTEM_EXACT = {"/dev/null", "/dev/stdin", "/dev/stdout", "/dev/stderr", "/dev/zero", "/dev/urandom",
                "/dev/random", "/dev/tty"}
SYSTEM_BIN = ("/usr/bin/", "/bin/", "/usr/local/bin/", "/usr/sbin/", "/sbin/")

LEAD = r"(?:^|[;&|`(\n]|\$\()\s*(?:(?:sudo|env|exec|nohup|xargs|command|time|nice)\s+|timeout\s+\S+\s+|\S+=\S*\s+)*"
NET_COMMANDS = re.compile(
    LEAD + r"(curl|wget|nc|ncat|netcat|socat|telnet|ssh|scp|sftp|rsync|ftp|lftp|aria2c|nslookup|dig|host|ping"
    r"|traceroute|gh)\b")
NET_SUBCOMMANDS = re.compile(
    r"\bgit\s+(?:-\S+\s+)*(clone|fetch|pull|push|ls-remote|submodule|remote\s+add)\b"
    r"|\bpip3?\s+(?:-\S+\s+)*(install|download)\b|\bpython3?(?:\.\d+)?\s+-m\s+pip\b|\buv\s+(pip|add|sync|run)\b"
    r"|\b(npm|pnpm|yarn)\s+(i|install|add)\b|\b(apt|apt-get|dnf|yum|brew|snap|cargo|go)\s+(install|get)\b"
    r"|/dev/(tcp|udp)/")
URL = re.compile(r"\b[a-zA-Z][a-zA-Z0-9+.-]*://[^\s'\"]+")
PY_NET = re.compile(
    r"\bimport\s+(socket|requests|httpx|aiohttp|urllib3|ftplib|smtplib|telnetlib|paramiko|websocket|websockets)\b"
    r"|\bfrom\s+(socket|requests|httpx|aiohttp|urllib|urllib3|http|ftplib|smtplib|xmlrpc)\b[\w.]*\s+import"
    r"|\bimport\s+(urllib|http|xmlrpc)\.\w+|\burllib\.request\b|\burlopen\s*\(|\bhttp\.client\b"
    r"|\bsocket\.(socket|create_connection)\b|\basyncio\.open_connection\b|\brequests\.(get|post|put|head|Session)\b"
    r"|\bsubprocess\.\w+\(\s*\[?\s*['\"](curl|wget|nc|ssh)\b")
ABS_PATH = re.compile(r"(?:(?<=[\s'\"=(,<>])|^)((?:~|\$HOME|\$\{HOME\})(?:/[^\s'\";|&<>()`]*)?|/[^\s'\";|&<>()`]*)")
DOTDOT = re.compile(r"(?:(?<=[\s'\"=(,<>])|^)(\.\.(?:/[^\s'\";|&<>()`]*)?)")
SCRIPT_SUFFIXES = {".py", ".sh", ".bash", ".pl", ".rb", ".js", ".mjs", ".ts", ".lua", ".tcl", ".r", ".php"}


class Audit:
    def __init__(self, trial: pathlib.Path) -> None:
        self.trial = pathlib.Path(os.path.realpath(trial))
        self.findings: list[str] = []
        self.notes: list[str] = []
        self.calls = 0
        self.seen: set[str] = set()
        self.cwds: set[str] = set()

    # ------------------------------------------------------------ paths
    def inside(self, path: str, base: pathlib.Path) -> bool:
        p = os.path.expanduser(path.replace("${HOME}", "~").replace("$HOME", "~"))
        full = os.path.normpath(os.path.join(str(base), p))
        real = os.path.realpath(full)
        t = str(self.trial)
        return all(x == t or x.startswith(t + os.sep) for x in (full, real))

    def outside_paths(self, text: str, base: pathlib.Path, command: bool) -> tuple[list[str], list[str]]:
        bad, system = [], []
        first_words = set()
        if command:
            for seg in re.split(r"[;&|\n`]|\$\(", text):
                words = seg.strip().split()
                while words and (re.match(r"^\w+=", words[0]) or words[0] in ("sudo", "env", "exec", "nohup",
                                                                               "time", "command")):
                    words = words[1:]
                if words:
                    first_words.add(words[0])
        for m in list(ABS_PATH.finditer(text)) + list(DOTDOT.finditer(text)):
            path = m.group(1).rstrip(",:")
            if path.endswith(".") and not path.endswith(".."):
                path = path[:-1]  # the end of a sentence
            if not path:
                continue
            if self.inside(path, base):
                continue
            if path in SYSTEM_EXACT or (path in first_words and path.startswith(SYSTEM_BIN)):
                system.append(path)
            else:
                bad.append(path)
        return sorted(set(bad)), sorted(set(system))

    # ------------------------------------------------------------ one call
    def flag(self, where: str, what: str, detail: str = "") -> None:
        self.findings.append(f"{where}: {what}" + (f"\n        {detail[:240]}" if detail else ""))

    def call(self, lineno: int, block: dict, cwd: pathlib.Path) -> None:
        name, inp = block.get("name") or "?", block.get("input") or {}
        if not isinstance(inp, dict):
            inp = {"value": inp}
        where = f"line {lineno}, {name}"
        if name in WEB_TOOLS:
            self.flag(where, "web tool", json.dumps(inp)[:240])
        elif name in AGENT_TOOLS:
            self.flag(where, "agent tool", json.dumps(inp)[:240])
        elif name.startswith("mcp__"):
            self.flag(where, "external (MCP) tool", json.dumps(inp)[:240])
        elif name in FILE_TOOLS:
            for key in FILE_TOOLS[name]:
                value = inp.get(key)
                if not isinstance(value, str) or not value:
                    continue
                if key in ("pattern", "glob") and not value.startswith(("/", "~", "..")):
                    continue
                prefix = re.split(r"[*?\[{]", value, maxsplit=1)[0] or "."
                if not self.inside(prefix, cwd):
                    self.flag(where, f"path outside the trial directory: {value}")
        elif name in SHELL_TOOLS:
            command = str(inp.get(SHELL_TOOLS[name], ""))
            bad, system = self.outside_paths(command, cwd, command=True)
            for path in bad:
                self.flag(where, f"path outside the trial directory: {path}", command)
            for path in system:
                self.notes.append(f"{where}: system path {path}")
            self.network(where, command, shell=True)
        elif name not in QUIET_TOOLS:
            self.flag(where, "unknown tool", json.dumps(inp)[:240])
        for key in WRITTEN_TEXT:
            if isinstance(inp.get(key), str):
                self.network(where, inp[key], shell=False, written=True)

    def network(self, where: str, text: str, shell: bool, written: bool = False) -> None:
        hits = []
        if shell:
            hits += [m.group(1) for m in NET_COMMANDS.finditer(text)]
            hits += [m.group(0).strip() for m in NET_SUBCOMMANDS.finditer(text)]
            hits += [m.group(0) for m in URL.finditer(text)]
        hits += [m.group(0).strip() for m in PY_NET.finditer(text)]
        if hits:
            what = "network use in text the session wrote" if written else "network use"
            self.flag(where, f"{what}: {', '.join(sorted(set(hits)))[:200]}", "" if written else text)

    # ------------------------------------------------------------ the transcript
    def transcript(self, path: pathlib.Path) -> None:
        with open(path, encoding="utf-8", errors="replace") as f:
            for lineno, line in enumerate(f, 1):
                if not line.strip():
                    continue
                try:
                    entry = json.loads(line)
                except ValueError:
                    self.flag(f"line {lineno}", "not a JSON line (the transcript may be damaged)")
                    continue
                if not isinstance(entry, dict):
                    continue
                cwd = self.trial
                if isinstance(entry.get("cwd"), str):
                    cwd = pathlib.Path(entry["cwd"])
                    if not self.inside(entry["cwd"], self.trial) and entry["cwd"] not in self.cwds:
                        self.cwds.add(entry["cwd"])
                        self.flag(f"line {lineno}", f"working directory outside the trial directory: {entry['cwd']}")
                message = entry.get("message")
                content = message.get("content") if isinstance(message, dict) else None
                if not isinstance(content, list):
                    continue
                for block in content:
                    if not isinstance(block, dict) or block.get("type") != "tool_use":
                        continue
                    key = str(block.get("id") or f"{lineno}:{block.get('name')}")
                    if key in self.seen:
                        continue
                    self.seen.add(key)
                    self.calls += 1
                    self.call(lineno, block, cwd)

    def leftover_scripts(self) -> None:
        """Every script left in the trial directory, for network use (links are not followed)."""
        for root, dirs, files in os.walk(self.trial, followlinks=False):
            dirs.sort()
            for name in sorted(files):
                p = pathlib.Path(root) / name
                if p.is_symlink() or not p.is_file() or p.stat().st_size > 2_000_000:
                    continue
                head = p.read_bytes()[:64].split(b"\n")[0]
                if p.suffix.lower() not in SCRIPT_SUFFIXES and not head.startswith(b"#!"):
                    continue
                shell = p.suffix.lower() in (".sh", ".bash") or (head.startswith(b"#!") and head.endswith(b"sh"))
                self.network(f"file {p.relative_to(self.trial)}", p.read_text(errors="replace"), shell=shell,
                             written=True)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("transcript")
    ap.add_argument("trial")
    args = ap.parse_args()
    transcript, trial = pathlib.Path(args.transcript), pathlib.Path(args.trial)
    if not transcript.is_file() or not trial.is_dir():
        print("audit: give an existing transcript file and trial directory", file=sys.stderr)
        return 2
    a = Audit(trial)
    a.transcript(transcript)
    a.leftover_scripts()
    print(f"Audit of {transcript.name} against {a.trial}")
    print(f"{a.calls} tool calls")
    if a.notes:
        print(f"\nNotes ({len(a.notes)}, not findings):")
        for n in a.notes:
            print(f"  - {n}")
    if a.findings:
        print(f"\nFindings ({len(a.findings)}):")
        for n in a.findings:
            print(f"  - {n}")
    if a.calls == 0:
        print("\nVERDICT: FLAGGED: no tool calls found (is this the right transcript?)")
        return 1
    if a.findings:
        print(f"\nVERDICT: FLAGGED: {len(a.findings)} findings in {a.calls} tool calls; review each")
        return 1
    print(f"\nVERDICT: CLEAN: {a.calls} tool calls, nothing outside the trial directory, no network, "
          "no web, agent or unknown tool")
    return 0


if __name__ == "__main__":
    sys.exit(main())
