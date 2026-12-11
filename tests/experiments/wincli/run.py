#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Run the corpus through one candidate and write the shape of every result.

    run.py --candidate NAME --out DIR [--only REGEX] [--passes N] [--budget SECONDS]

Candidates on Windows (the judge):

    truth        cmd.exe for the cmd and tools groups, PowerShell 7 for ps
    ps51         Windows PowerShell 5.1 for the ps group (a noise floor: how
                 far Windows' own older shell is from its newer one)

Candidates on Linux:

    wine-cmd     Wine's cmd.exe and Wine's own tools (cmd, tools)
    wine-pwsh    PowerShell 7 for Windows under Wine (ps)
    pwsh-native  PowerShell 7 for Linux, as shipped (ps)
    pwsh-compat  PowerShell 7 for Linux with the TurWinCompat module (ps)
    router       tur-winshell (all groups)
    bash-shims   the line pasted into bash, with tur-winshell's tool names
                 on PATH (cmd, tools)

Linux candidates read their surroundings from the environment:
WINCLI_PREFIX (the Wine prefix), WINCLI_WINE, WINCLI_PWSH, WINCLI_PWSH_WIN
(Windows path of pwsh.exe inside the prefix), WINCLI_MODULE, WINCLI_WINSHELL,
WINCLI_SHIMBIN. Nothing here is run on a development machine: CI only.

Wine and pipes (run 43557334087). The first Wine command in a Windows
environment starts Wine's long-lived processes (the services, ...) and
they inherit that command's standard output and error. With a persistent
wineserver they never exit, so a reader of those pipes never sees the end:
in that run the first Wine command of every environment hung until its
timeout, after printing its output. So before anything is measured, each
environment is started once with every output going to a log file
(warm_prefix), and wineserver is never given a pipe of ours.
"""

from __future__ import annotations

import argparse
import base64
import json
import os
import pathlib
import re
import selectors
import signal
import subprocess
import sys
import tempfile
import time
import traceback

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import corpus  # noqa: E402
import fixture  # noqa: E402
import shape  # noqa: E402

WINDOWS = os.name == "nt"
GROUPS = {
    "truth": {"cmd", "tools", "ps"},
    "ps51": {"ps"},
    "wine-cmd": {"cmd", "tools"},
    "wine-pwsh": {"ps"},
    "pwsh-native": {"ps"},
    "pwsh-compat": {"ps"},
    "router": {"cmd", "tools", "ps"},
    "bash-shims": {"cmd", "tools"},
}
PS_PREFIX = "$ProgressPreference = 'SilentlyContinue'; "
PWSH_ARGS = ["-NoLogo", "-NoProfile", "-NonInteractive", "-EncodedCommand"]
# Ways to start .NET under Wine, tried in order until one prints the marker.
WINE_PWSH_VARIANTS = [
    {},
    {"DOTNET_EnableWriteXorExecute": "0"},
    {"DOTNET_SYSTEM_GLOBALIZATION_INVARIANT": "1"},
    {"DOTNET_SYSTEM_GLOBALIZATION_INVARIANT": "1", "DOTNET_EnableWriteXorExecute": "0"},
    {"DOTNET_SYSTEM_GLOBALIZATION_INVARIANT": "1", "DOTNET_EnableWriteXorExecute": "0",
     "DOTNET_TieredCompilation": "0"},
]
# Candidates whose commands start Wine in their Windows environment.
WINE_USERS = {"wine-cmd", "wine-pwsh", "router", "bash-shims", "pwsh-compat"}
# Wine's own messages. The corpus runs of plain Wine (wine-cmd, wine-pwsh)
# keep Wine's errors, without the fixme flood; they go to the command's
# standard error, which is recorded but never scored. TUR's own candidates
# keep Wine quiet (-all), as the product would. Starting an environment and
# the bring-up use the diagnostic setting, into a log file.
CORPUS_WINEDEBUG = os.environ.get("WINCLI_WINEDEBUG", "fixme-all")
DIAG_WINEDEBUG = os.environ.get("WINCLI_DIAG_WINEDEBUG", "+timestamp,+pid,+loaddll,fixme-all")
# What is kept of a command's output; the rest is counted and dropped, so
# that a command that prints forever cannot fill the runner's memory (run
# 43557334087: bash-shims was killed with SIGKILL while Wine's xcopy asked
# "file or directory?" in a loop on an empty standard input).
KEEP_STDOUT = 1 << 20
KEEP_STDERR = 1 << 18
WARM_TIMEOUT = 240


def wine_logged(argv: list[str], env: dict, log_path: pathlib.Path, timeout: float, cwd=None) -> dict:
    """Run a Wine helper with its output going to a log file, never to a
    pipe of ours, under a hard timeout; what happened, and how long it took."""
    started = time.time()
    outcome: object
    try:
        with open(log_path, "ab") as log:
            log.write(f"\n=== {time.strftime('%H:%M:%S')} {' '.join(argv)} (timeout {timeout} s)\n".encode())
            log.flush()
            proc = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=log, stderr=log, env=env,
                                    cwd=cwd, start_new_session=True)
            try:
                outcome = proc.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                outcome = "timeout"
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except OSError:
                    pass
                try:
                    proc.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    pass
            log.write(f"=== {time.strftime('%H:%M:%S')} ended: {outcome} after "
                      f"{round(time.time() - started, 2)} s\n".encode())
    except OSError as err:
        outcome = f"could not start: {err}"
    return {"cmd": " ".join(argv[-4:]), "exit": outcome, "secs": round(time.time() - started, 2)}


def warm_prefix(prefix: pathlib.Path, wine: str, log_path: pathlib.Path) -> list[dict]:
    """Start a Windows environment once, before anything is measured: a
    persistent wineserver, then a first command that starts Wine's
    long-lived processes, all with their output in the log file."""
    env = {**os.environ, "WINEPREFIX": str(prefix), "WINEDEBUG": DIAG_WINEDEBUG,
           # Only matters if Wine decides to update the environment: then no
           # Mono or Gecko installer is offered (there is no display).
           "WINEDLLOVERRIDES": "mscoree=;mshtml="}
    steps = [wine_logged(["wineserver", "-p"], env, log_path, 60)]
    steps.append(wine_logged([wine, "cmd.exe", "/d", "/c", "echo tur-warm-1"], env, log_path, WARM_TIMEOUT,
                             cwd=str(prefix)))
    steps.append(wine_logged([wine, "cmd.exe", "/d", "/c", "echo tur-warm-2"], env, log_path, 120, cwd=str(prefix)))
    return steps


def _collect(proc: subprocess.Popen, timeout: float) -> tuple[bytes, bytes, bool, int, int]:
    """Read a child's standard output and error until both end or the time
    is up; keep at most KEEP_STDOUT / KEEP_STDERR bytes of each. When the
    time is up, kill the child's process group and drain for 20 s more; a
    pipe still held after that (by something outside the group) is given up.
    (stdout, stderr, timed out, stdout bytes seen, stderr bytes seen)."""
    out_fd, err_fd = proc.stdout.fileno(), proc.stderr.fileno()
    keep = {out_fd: bytearray(), err_fd: bytearray()}
    limit = {out_fd: KEEP_STDOUT, err_fd: KEEP_STDERR}
    seen = {out_fd: 0, err_fd: 0}
    sel = selectors.DefaultSelector()
    for fd in keep:
        sel.register(fd, selectors.EVENT_READ)

    def pump(deadline: float) -> bool:
        while sel.get_map():
            left = deadline - time.monotonic()
            if left <= 0:
                return False
            for key, _ in sel.select(min(left, 1.0)):
                try:
                    data = os.read(key.fd, 65536)
                except OSError:
                    data = b""
                if not data:
                    sel.unregister(key.fd)
                    continue
                seen[key.fd] += len(data)
                room = limit[key.fd] - len(keep[key.fd])
                if room > 0:
                    keep[key.fd] += data[:room]
        return True

    deadline = time.monotonic() + timeout
    finished = pump(deadline)
    if finished:
        try:
            proc.wait(timeout=max(1.0, deadline - time.monotonic()))
        except subprocess.TimeoutExpired:
            finished = False
    if not finished:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except OSError:
            pass
        pump(time.monotonic() + 20)
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                pass
    for fd in list(sel.get_map()):
        sel.unregister(fd)
    sel.close()
    proc.stdout.close()
    proc.stderr.close()
    return bytes(keep[out_fd]), bytes(keep[err_fd]), not finished, seen[out_fd], seen[err_fd]


def _wait_files(proc: subprocess.Popen, files: tuple, timeout: float) -> tuple[bytes, bytes, bool, int, int]:
    """The fallback of _collect: output in two temporary files, so only the
    child itself has to end, not every process that inherited its output.
    A file that grows past 64 MiB stops the command (the runner's disk)."""
    cap = 64 << 20
    deadline = time.monotonic() + timeout
    timed_out = False
    while proc.poll() is None:
        sizes = [os.fstat(f.fileno()).st_size for f in files]
        if time.monotonic() > deadline or max(sizes) > cap:
            timed_out = True
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except OSError:
                pass
            try:
                proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                pass
            break
        time.sleep(0.05)
    kept = []
    for f, limit in zip(files, (KEEP_STDOUT, KEEP_STDERR)):
        size = os.fstat(f.fileno()).st_size
        f.seek(0)
        kept.append((f.read(limit), size))
        f.close()
    return kept[0][0], kept[1][0], timed_out, kept[0][1], kept[1][1]


def decode(data: bytes) -> str:
    if not data:
        return ""
    if len(data) >= 4 and data[1::2].count(0) > len(data) // 4:
        return data.decode("utf-16-le", errors="replace")
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        return data.decode("cp437", errors="replace")


def encoded(script: str) -> str:
    return base64.b64encode(script.encode("utf-16-le")).decode()


class Candidate:
    """How one candidate starts a command line of a given shell."""

    def __init__(self, name: str):
        self.name = name
        self.meta: dict = {"candidate": name}
        env = os.environ
        if WINDOWS:
            self.fix = pathlib.Path(r"C:\turfix")
            self.pwsh = env.get("WINCLI_PWSH_EXE", "pwsh.exe")
        else:
            self.prefix = pathlib.Path(env["WINCLI_PREFIX"])
            self.fix = self.prefix / "drive_c" / "turfix"
            self.wine = env.get("WINCLI_WINE", "wine")
            self.pwsh = env.get("WINCLI_PWSH", "pwsh")
            self.pwsh_win = env.get("WINCLI_PWSH_WIN", r"C:\Program Files\PowerShell\7\pwsh.exe")
            self.module = env.get("WINCLI_MODULE", str(HERE / "compat" / "TurWinCompat"))
            self.winshell = env.get("WINCLI_WINSHELL", str(HERE / "winshell" / "tur-winshell"))
            self.shimbin = env.get("WINCLI_SHIMBIN", "")
            self.rcfile = self.prefix / "drive_c" / "turrun" / "rc.txt"
            self.wine_env: dict[str, str] = {}
            self.winedebug = CORPUS_WINEDEBUG
            self.wine_log = self.prefix.parent / f"{self.prefix.name}-wine.log"
        # "pipes", as on the judge; "files" only as the recorded fallback of
        # _pipe_hang (plain Wine candidates).
        self.capture = "pipes"

    # -- the Windows environment ---------------------------------------------

    def warm(self, why: str) -> None:
        """Start the environment (see warm_prefix); recorded in meta.json."""
        steps = warm_prefix(self.prefix, self.wine, self.wine_log)
        self.meta.setdefault("wine_starts", []).append({"why": why, "steps": steps})

    def reset_wine(self, why: str) -> None:
        """Stop everything in the environment, then start it again: what a
        timed-out command left running would hold the next one up."""
        resets = self.meta.setdefault("wine_starts", [])
        if len(resets) > 12:
            return  # recorded enough; the six-timeouts rule stops the candidate
        env = {**os.environ, "WINEPREFIX": str(self.prefix)}
        stop = wine_logged(["wineserver", "-k"], env, self.wine_log, 60)
        self.warm(why)
        resets[-1]["stopped_first"] = stop

    # -- starting things ---------------------------------------------------

    def _spawn(self, argv, env_extra=None, timeout=90, cwd=None):
        env = os.environ.copy()
        env["NO_COLOR"] = "1"
        if env_extra:
            env.update(env_extra)
        kwargs: dict = {"stdin": subprocess.DEVNULL, "stdout": subprocess.PIPE, "stderr": subprocess.PIPE,
                        "cwd": str(cwd or self.fix), "env": env}
        files = None
        if not WINDOWS:
            kwargs["start_new_session"] = True
            if self.capture == "files":
                files = (tempfile.TemporaryFile(), tempfile.TemporaryFile())
                kwargs["stdout"], kwargs["stderr"] = files
        started = time.time()
        try:
            proc = subprocess.Popen(argv, **kwargs)
        except OSError as err:
            if files:
                for f in files:
                    f.close()
            return {"exit": None, "stdout": "", "stderr": f"could not start: {err}", "timeout": False, "secs": 0.0}
        if not WINDOWS:
            if files is not None:
                out, err, timed_out, out_bytes, err_bytes = _wait_files(proc, files, timeout)
            else:
                out, err, timed_out, out_bytes, err_bytes = _collect(proc, timeout)
            result = {"exit": proc.returncode, "stdout": decode(out), "stderr": decode(err), "timeout": timed_out,
                      "secs": round(time.time() - started, 2)}
            if out_bytes > len(out) or err_bytes > len(err):
                result["dropped"] = {"stdout_bytes": out_bytes, "stderr_bytes": err_bytes,
                                     "kept": [len(out), len(err)]}
            return result
        # Windows (the judge): unchanged since the truth of run 43557334087.
        timed_out = False
        try:
            out, err = proc.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            timed_out = True
            if WINDOWS:
                subprocess.run(["taskkill", "/F", "/T", "/PID", str(proc.pid)], capture_output=True, check=False)
            else:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except OSError:
                    pass
            try:
                out, err = proc.communicate(timeout=20)
            except subprocess.TimeoutExpired:
                proc.kill()
                out, err = b"", b""
        return {"exit": proc.returncode, "stdout": decode(out), "stderr": decode(err), "timeout": timed_out,
                "secs": round(time.time() - started, 2)}

    def _wine(self, cmdline: str, timeout: int, env_extra=None):
        """A Windows command line, exactly as given, in the prefix."""
        try:
            self.rcfile.unlink()
        except OSError:
            pass
        env = {"WINEPREFIX": str(self.prefix), "WINEDEBUG": self.winedebug, "TURRUN_CMDLINE": cmdline,
               "TURRUN_RC": r"C:\turrun\rc.txt"}
        env.update(self.wine_env)
        if env_extra:
            env.update(env_extra)
        result = self._spawn([self.wine, r"C:\turrun\turrun.exe"], env, timeout)
        try:
            result["exit"] = int(self.rcfile.read_text().strip())
        except (OSError, ValueError):
            pass
        if result["timeout"]:
            # Whatever the command left running would hold the next one up.
            # (wineserver used to be called here with captured output: the
            # restarted server kept the pipe open and the call never returned.)
            self.reset_wine(f"after a timeout: {cmdline[:120]}")
        return result

    def run(self, shell: str, line: str, timeout: int) -> dict:
        name = self.name
        if name == "truth":
            if shell == "cmd":
                return self._spawn(f'cmd.exe /d /s /c "{line}"', None, timeout)
            return self._spawn([self.pwsh, *PWSH_ARGS, encoded(PS_PREFIX + line)], None, timeout)
        if name == "ps51":
            return self._spawn(["powershell.exe", *PWSH_ARGS, encoded(PS_PREFIX + line)], None, timeout)
        if name == "wine-cmd":
            return self._wine(f'cmd.exe /d /s /c "{line}"', timeout)
        if name == "wine-pwsh":
            return self._wine(f'"{self.pwsh_win}" {" ".join(PWSH_ARGS)} {encoded(PS_PREFIX + line)}', timeout)
        if name == "pwsh-native":
            return self._spawn([self.pwsh, *PWSH_ARGS, encoded(PS_PREFIX + line)], None, timeout)
        if name == "pwsh-compat":
            script = f"{PS_PREFIX}Import-Module '{self.module}' -DisableNameChecking; {line}"
            return self._spawn([self.pwsh, *PWSH_ARGS, encoded(script)], self._tur_env(), timeout)
        if name == "router":
            rc = self.prefix / "winshell-rc.txt"
            try:
                rc.unlink()
            except OSError:
                pass
            env = self._tur_env()
            env["TUR_WINSHELL_RCFILE"] = str(rc)
            result = self._spawn([sys.executable, self.winshell, "--shell", shell, "-c", line], env, timeout)
            try:
                result["exit"] = int(rc.read_text().strip())
            except (OSError, ValueError):
                pass
            return result
        if name == "bash-shims":
            env = self._tur_env()
            env["PATH"] = self.shimbin + os.pathsep + os.environ.get("PATH", "")
            return self._spawn(["bash", "-c", line], env, timeout)
        raise SystemExit(f"unknown candidate {name}")

    def _tur_env(self) -> dict:
        return {"TUR_WINPREFIX": str(self.prefix), "WINEPREFIX": str(self.prefix), "WINEDEBUG": "-all",
                "TUR_WINE": self.wine, "TUR_PWSH": self.pwsh, "TUR_WINSHELL": self.winshell,
                "TUR_WINCOMPAT": self.module, "TUR_PWSH_WIN": self.pwsh_win,
                # winshell/tur-winshim: one line per start of the bridge's helper
                "TURSHIM_DIAG": str(self.wine_log.parent / "turshim-diag.log")}

    # -- bring-up ------------------------------------------------------------

    def _note_in_log(self, title: str, result: dict) -> None:
        """A bring-up's whole standard error, with Wine's diagnostics, in the log."""
        try:
            with open(self.wine_log, "a", encoding="utf-8", errors="replace") as log:
                log.write(f"\n=== {time.strftime('%H:%M:%S')} {title}: exit={result.get('exit')} "
                          f"timeout={result.get('timeout')} secs={result.get('secs')}\n--- stdout\n"
                          f"{result.get('stdout', '')[-4000:]}\n--- stderr\n{result.get('stderr', '')}\n")
        except OSError:
            pass

    def _pipe_hang(self, result: dict, marker: str) -> bool:
        """Run 43557334087's hang despite the warm start (the command printed
        its output, then its pipes never ended): switch this plain Wine
        candidate to output files, record why, and say so (True: try again)."""
        if WINDOWS or self.name not in ("wine-cmd", "wine-pwsh") or self.capture == "files":
            return False
        if not (result["timeout"] and marker in result["stdout"]):
            return False
        self.capture = "files"
        self.meta["capture"] = {"mode": "files", "why": "the bring-up printed its marker and then timed out with "
                                "pipes; output goes to files from here on", "first_try": {
                                    "exit": result["exit"], "secs": result["secs"],
                                    "stderr": result["stderr"][-1500:]}}
        return True

    def bring_up(self) -> bool:
        """Check the candidate starts at all; record how. False: do not run."""
        if WINDOWS or self.name not in ("wine-cmd", "wine-pwsh"):
            return self._bring_up()
        self.winedebug = DIAG_WINEDEBUG
        try:
            return self._bring_up()
        finally:
            self.winedebug = CORPUS_WINEDEBUG

    def _bring_up(self) -> bool:
        marker = "turok-" + str(os.getpid())
        if self.name in ("truth", "ps51", "pwsh-native", "pwsh-compat"):
            result = self.run("ps", f"'{marker}'; $PSVersionTable.PSVersion.ToString()", 180)
            self.meta["powershell"] = result["stdout"].strip().splitlines()[-1:] or [result["stderr"][-300:]]
            if self.name == "truth":
                self.meta["cmd"] = self.run("cmd", "ver", 60)["stdout"].strip()
            if marker not in result["stdout"]:
                self.meta["bring_up"] = {"ok": False, "exit": result["exit"], "stderr": result["stderr"][-2000:]}
                return self.name in ("truth",)
            self.meta["bring_up"] = {"ok": True}
            return True
        if self.name == "wine-pwsh":
            tried = []
            timeouts = 0
            for variant in WINE_PWSH_VARIANTS:
                self.wine_env = dict(variant)
                result = self.run("ps", f"'{marker}'; $PSVersionTable.PSVersion.ToString()", 240)
                if not WINDOWS:
                    self._note_in_log(f"bring-up, variant {variant}", result)
                if self._pipe_hang(result, marker):
                    result = self.run("ps", f"'{marker}'; $PSVersionTable.PSVersion.ToString()", 240)
                    self._note_in_log(f"bring-up, variant {variant}, output to files", result)
                ok = marker in result["stdout"] and not result["timeout"]
                tried.append({"env": variant, "ok": ok, "exit": result["exit"], "secs": result["secs"],
                              "timeout": result["timeout"], "stdout": result["stdout"][-400:],
                              "stderr": result["stderr"][-1500:]})
                if ok:
                    break
                timeouts += bool(result["timeout"])
                if timeouts >= 2:
                    break  # two variants that hang: the others would only cost time
            self.meta["bring_up"] = {"ok": tried[-1]["ok"], "variants": tried}
            return tried[-1]["ok"]
        if self.name in ("wine-cmd", "router", "bash-shims"):
            shell = "cmd"
            result = self.run(shell, f"echo {marker}", 180)
            if not WINDOWS:
                self._note_in_log("bring-up", result)
            if self._pipe_hang(result, marker):
                result = self.run(shell, f"echo {marker}", 180)
                self._note_in_log("bring-up, output to files", result)
            self.meta["bring_up"] = {"ok": marker in result["stdout"], "exit": result["exit"],
                                     "secs": result["secs"], "timeout": result["timeout"],
                                     "stdout": result["stdout"][-400:], "stderr": result["stderr"][-1500:]}
            return marker in result["stdout"]
        return True


def run_corpus(cand: Candidate, entries: list[dict], out_dir: pathlib.Path, suffix: str,
               budget: float = 0, started: float | None = None) -> None:
    shapes: dict = {}
    raw: dict = {}
    timeouts_in_a_row = 0
    aborted = None
    started = started or time.time()

    def save() -> None:
        (out_dir / f"shapes{suffix}.json").write_text(json.dumps(shapes, indent=1, sort_keys=True))
        (out_dir / f"raw{suffix}.json").write_text(json.dumps(raw, indent=1, sort_keys=True))

    for n, entry in enumerate(entries, 1):
        ident = entry["id"]
        if not aborted and budget and time.time() - started > budget:
            aborted = f"not run: the candidate's time budget ({int(budget)} s) was used up"
        if aborted:
            shapes[ident] = {"notrun": aborted}
            continue
        try:
            fixture.build(cand.fix)
            pre = None
            if entry.get("pre"):
                pre = cand.run(entry["shell"], entry["pre"], 180)
            result = cand.run(entry["shell"], entry["cmd"], entry.get("timeout", 90))
            result["files"] = fixture.state(cand.fix)
            shapes[ident] = shape.compute(entry, result)
        except Exception as err:  # noqa: BLE001 - one entry must not take the others down
            shapes[ident] = {"notrun": f"not run: harness error {type(err).__name__}: {err}"[:300]}
            raw[ident] = {"cmd": entry["cmd"], "harness_error": traceback.format_exc()[-3000:]}
            print(f"[{cand.name}{suffix}] {n}/{len(entries)} {ident} HARNESS ERROR {type(err).__name__}: {err}",
                  flush=True)
            save()
            continue
        shapes[ident]["stderr_empty"] = not result["stderr"].strip()
        # The command itself was not found: on a judge, an environment
        # failure that score.py must not take as Windows' answer
        # (shape.judges_problem).
        shapes[ident]["not_found"] = bool(shape.PROGRAM_MISSING.search(result["stderr"] + "\n" + result["stdout"]))
        shapes[ident]["answer"] = bool(re.search(r"(?m)^tur-winshell: (answer|refused|explain)", result["stderr"]))
        shapes[ident]["secs"] = result["secs"]
        record = {"cmd": entry["cmd"], "exit": result["exit"], "timeout": result["timeout"],
                  "secs": result["secs"]}
        if cand.name in ("truth", "ps51") and entry.get("help"):
            record["stdout"] = f"<help text not kept: {len(result['stdout'])} characters>"
        else:
            record["stdout"] = result["stdout"][:20000]
        record["stderr"] = result["stderr"][:6000]
        if result.get("dropped"):
            record["dropped"] = result["dropped"]
        if pre:
            record["pre_exit"] = pre["exit"]
        raw[ident] = record
        timeouts_in_a_row = timeouts_in_a_row + 1 if result["timeout"] else 0
        if timeouts_in_a_row >= 6:
            aborted = "not run: the candidate timed out six times in a row and was stopped"
        print(f"[{cand.name}{suffix}] {n}/{len(entries)} {ident} exit={result['exit']} "
              f"{result['secs']}s{' TIMEOUT' if result['timeout'] else ''}"
              f"{' OUTPUT-DROPPED' if result.get('dropped') else ''}", flush=True)
        save()  # after every command: a candidate that dies keeps what it measured
    save()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--candidate", required=True, choices=sorted(GROUPS))
    parser.add_argument("--out", required=True)
    parser.add_argument("--only", default="")
    parser.add_argument("--passes", type=int, default=1)
    parser.add_argument("--budget", type=float, default=0,
                        help="seconds for the whole candidate; commands not started by then are recorded as not run")
    args = parser.parse_args()

    out_dir = pathlib.Path(args.out) / args.candidate
    out_dir.mkdir(parents=True, exist_ok=True)
    cand = Candidate(args.candidate)
    entries = [e for e in corpus.CORPUS if e["group"] in GROUPS[args.candidate]]
    if args.candidate in ("truth", "ps51"):
        entries = [e for e in entries if e["truth"]]
    if os.environ.get("WINCLI_FRESH") != "1":
        entries = [e for e in entries if not e["fresh"]]
    if args.only:
        entries = [e for e in entries if re.search(args.only, e["id"])]
    cand.meta["entries"] = len(entries)

    def write_meta() -> None:
        (out_dir / "meta.json").write_text(json.dumps(cand.meta, indent=1, sort_keys=True))

    started = time.time()
    timings = cand.meta.setdefault("timings", {})
    try:
        fixture.build(cand.fix)
        if not WINDOWS:
            cand.wine_log = out_dir / "wine.log"
            cand.meta["winedebug"] = {"corpus": cand.winedebug if args.candidate in ("wine-cmd", "wine-pwsh")
                                      else "-all", "diagnostic": DIAG_WINEDEBUG}
            if args.candidate in WINE_USERS:
                cand.warm("before the bring-up")
                timings["warm"] = round(time.time() - started, 2)
        mark = time.time()
        ok = cand.bring_up()
        timings["bring_up"] = round(time.time() - mark, 2)
    except Exception as err:  # noqa: BLE001 - recorded, and the candidate is not run
        ok = False
        cand.meta["bring_up"] = {"ok": False, "error": f"{type(err).__name__}: {err}",
                                 "trace": traceback.format_exc()[-3000:]}
    write_meta()
    if not ok:
        note = "not run: the candidate did not start (see meta.json)"
        (out_dir / "shapes.json").write_text(json.dumps({e["id"]: {"notrun": note} for e in entries}, indent=1))
        print(f"[{args.candidate}] did not start: {json.dumps(cand.meta.get('bring_up'))[:3000]}", flush=True)
    else:
        mark = time.time()
        try:
            for n in range(args.passes):
                run_corpus(cand, entries, out_dir, "" if n == 0 else str(n + 1), args.budget, started)
        except Exception as err:  # noqa: BLE001 - run_corpus saved what it had
            cand.meta["error"] = {"what": f"{type(err).__name__}: {err}", "trace": traceback.format_exc()[-3000:]}
            print(f"[{args.candidate}] stopped by a harness error: {err}", flush=True)
        timings["corpus"] = round(time.time() - mark, 2)
    cand.meta["seconds"] = round(time.time() - started)
    write_meta()
    return 0


if __name__ == "__main__":
    sys.exit(main())
