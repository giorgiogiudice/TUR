# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""One virtual machine of the experiment: QEMU, its TPM, its control socket, the agent.

Used for both configurations: the stand-in PC ("native") and TUR's guest.
The command line comes from dualrunlib.qemu; this module adds what a test
needs around it: a software TPM, the fallback over Hyper-V enlightenment
sets, screenshots with their text read back (so that a hung start says what
is on the screen), pointer and key input, and the line protocol of TUR's
test agent on the serial port.
"""

from __future__ import annotations

import base64
import json
import os
import pathlib
import queue
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time

HERE = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE))

from dualrunlib import qemu  # noqa: E402
from dualrunlib.qmp import Qmp, QmpError  # noqa: E402

PREFIX = "@@DR@@"

# The experiment's time budget (time.time() value), set by ci/experiment.py. Every wait in
# this module is cut to it, so no single wait runs past the budget.
DEADLINE: float | None = None

# QEMU runs below the runner's own processes in two ways (run 48440550631 lost its runner;
# starvation is one candidate): a lower scheduling priority, and a raised out-of-memory
# score, so that the kernel's out-of-memory killer takes QEMU and not the runner's agent.
# Raising one's own score needs no privilege; whether it took is read back and recorded.
QEMU_NICE = 10
QEMU_OOM_SCORE_ADJ = 500

# The machines started and not yet ended, newest last (ci/heartbeat.py reports the newest).
LIVE: list = []

# Text recognition of a screen picture runs at the lowest priority and on one thread (tesseract's OpenMP
# would otherwise take several of the host's four processors while the guest starts): the early screen
# samples read the screen every 5 s for the first 90 s of every start, and must not slow the guest.
OCR_PREFIX = ["nice", "-n", "19"] if shutil.which("nice") else []


def raise_oom_score(pid: int, value: int = QEMU_OOM_SCORE_ADJ) -> dict:
    """Write /proc/<pid>/oom_score_adj (sudo -n as the fallback); returns what it reads back."""
    path = pathlib.Path(f"/proc/{pid}/oom_score_adj")
    record: dict = {"asked": value}
    try:
        path.write_text(str(value))
        record["how"] = "direct"
    except OSError as error:
        record["direct_error"] = str(error)[:120]
        try:
            done = subprocess.run(["sudo", "-n", "tee", str(path)], input=str(value), capture_output=True,
                                  text=True, timeout=10)
            record["how"] = "sudo" if done.returncode == 0 else f"sudo failed: {done.stderr.strip()[:120]}"
        except (OSError, subprocess.TimeoutExpired) as error2:
            record["how"] = f"sudo failed: {error2}"[:160]
    try:
        record["read_back"] = int(path.read_text().strip())
    except (OSError, ValueError):
        record["read_back"] = None
    record["ok"] = record["read_back"] == value
    return record


def read_priority(pid: int, proc: str | pathlib.Path = "/proc") -> dict:
    """The process's nice value and its name, read at the same moment.

    Run 48592965021 read the nice value right after `subprocess.Popen` returned, when `nice`
    had not yet lowered its priority and executed QEMU: 0 in every start. Read after QEMU has
    started, and with the process name, so that the record shows it was QEMU that was read."""
    base = pathlib.Path(proc) / str(pid)
    record: dict = {"nice": None, "process_name": None}
    try:
        stat = (base / "stat").read_text()
        record["nice"] = int(stat[stat.rindex(")") + 2:].split()[16])     # field 19
        record["process_name"] = stat[stat.index("(") + 1:stat.rindex(")")]
    except (OSError, ValueError, IndexError):
        pass
    try:
        record["process_name"] = (base / "comm").read_text().strip() or record["process_name"]
    except OSError:
        pass
    return record


def bounded(timeout: float) -> float:
    """`timeout`, cut to what is left of the time budget (never negative)."""
    if DEADLINE is None:
        return timeout
    return max(0.0, min(timeout, DEADLINE - time.time()))


class AgentError(Exception):
    """The agent did not answer, or the script it ran failed."""


MACHINE_GONE = "the machine exited before the agent answered"


class Agent:
    def __init__(self, path: str, log: pathlib.Path):
        self.path = path
        self.log = open(log, "ab")
        self.messages: "queue.Queue[dict]" = queue.Queue()
        self.sock: socket.socket | None = None
        self.next_id = 1
        self.hello: dict | None = None
        self.closed = False
        self.thread = threading.Thread(target=self._reader, daemon=True)

    def connect(self, timeout: float = 30) -> None:
        deadline = time.time() + timeout
        while True:
            try:
                self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                self.sock.connect(self.path)
                break
            except OSError:
                self.sock.close()
                if time.time() > deadline:
                    raise AgentError(f"cannot connect to the serial socket {self.path}")
                time.sleep(0.2)
        self.thread.start()

    def _reader(self) -> None:
        buffer = b""
        while not self.closed:
            try:
                chunk = self.sock.recv(65536)
            except OSError:
                break
            if not chunk:
                break
            buffer += chunk
            while b"\n" in buffer:
                line, buffer = buffer.split(b"\n", 1)
                text = line.decode("latin-1").strip("\r")
                at = text.find(PREFIX)
                if at < 0:
                    self.log.write(line + b"\n")
                    self.log.flush()
                    continue
                try:
                    message = json.loads(text[at + len(PREFIX):])
                    if isinstance(message, dict) and message.get("ev") == "hello":
                        # When the line arrived, so that a start's time to the agent does not depend on how
                        # long the harness's loop took to look (screen samples run in that loop).
                        message["received_epoch"] = round(time.time(), 3)
                    self.messages.put(message)
                except ValueError:
                    self.log.write(b"[unparsed] " + line[:300] + b"\n")
            if len(buffer) > 16 * 1024 * 1024:
                buffer = b""

    def wait_hello(self, timeout: float, alive=lambda: True) -> dict | None:
        """The agent's first line after it started, or None."""
        deadline = time.time() + bounded(timeout)
        while time.time() < deadline and alive():
            try:
                message = self.messages.get(timeout=1)
            except queue.Empty:
                continue
            if message.get("ev") == "hello":
                self.hello = message
                return message
        return None

    def ps(self, script: str, timeout: float = 180, alive=None) -> str:
        """Run a PowerShell script in the guest and return what it printed.

        `alive`: a callable; when it says the machine has gone, stop waiting at once (run
        48592965021 waited 60 s for an answer to `shutdown` from a QEMU that had already exited)."""
        if self.sock is None:
            raise AgentError("not connected")
        asked, timeout = timeout, bounded(timeout)
        if timeout <= 0:
            raise AgentError("not sent: the time budget is used up")
        number = self.next_id
        self.next_id += 1
        request = {"id": number, "b64": base64.b64encode(script.encode()).decode()}
        try:
            self.sock.sendall((PREFIX + json.dumps(request) + "\n").encode())
        except OSError as error:
            raise AgentError(f"cannot send: {error}")
        deadline = time.time() + timeout
        while time.time() < deadline:
            try:
                message = self.messages.get(timeout=1)
            except queue.Empty:
                if alive is not None and not alive():
                    raise AgentError(MACHINE_GONE)
                continue
            if message.get("id") != number:
                continue
            text = base64.b64decode(message.get("out") or "").decode("utf-8", "replace")
            if not message.get("ok"):
                raise AgentError(f"the script failed: {text.strip()[:600]}")
            return text
        raise AgentError(f"no answer within {timeout:.0f} s" + (" (cut to the time budget)" if timeout < asked else ""))

    def json(self, script: str, timeout: float = 180):
        """Run a script whose last line is JSON."""
        text = self.ps(script, timeout)
        for line in reversed(text.strip().splitlines()):
            line = line.strip()
            if line.startswith("{") or line.startswith("["):
                return json.loads(line)
        raise AgentError(f"no JSON in the answer: {text.strip()[:300]}")

    def close(self) -> None:
        self.closed = True
        try:
            if self.sock:
                self.sock.close()
        except OSError:
            pass


class Machine:
    def __init__(self, name: str, cfg: dict, out: pathlib.Path, run: pathlib.Path, tpm_dir: pathlib.Path | None = None):
        self.name = name
        self.cfg = dict(cfg)
        self.out = out
        self.run = run
        self.tpm_dir = tpm_dir
        out.mkdir(parents=True, exist_ok=True)
        run.mkdir(parents=True, exist_ok=True)
        self.cfg["name"] = name
        self.cfg["qmp"] = str(run / "qmp.sock")
        self.cfg["serial"] = str(run / "serial.sock")
        self.process: subprocess.Popen | None = None
        self.swtpm: subprocess.Popen | None = None
        self.qmp: Qmp | None = None
        self.agent = Agent(self.cfg["serial"], out / "serial.log")
        self.agent2: Agent | None = None         # the second channel (cfg second_channel; report 5.30)
        if self.cfg.pop("second_channel", False):
            self.cfg["serial2"] = str(run / "serial2.sock")
            self.agent2 = Agent(self.cfg["serial2"], out / "serial2.log")
        self.agents = [a for a in (self.agent, self.agent2) if a is not None]      # `agent` can become the second one
        self.started = 0.0
        self.shots = 0
        self.hyperv_used: list[str] | None = None
        self.oom: dict | None = None             # QEMU's out-of-memory score and priority, as read back
        self.exited_at: float | None = None      # when QEMU was first seen to have exited (time.time())
        self.last_shot: dict = {}                # what the last screenshot cost: grab_s, ocr_s
        self.exit_events: list[dict] = []        # QMP events read once QEMU exited (exit_reason)
        self.early_exit: dict | None = None      # QEMU ended with guest-reset within its first 3 s (start)

    # -- life cycle -------------------------------------------------------

    def _start_tpm(self) -> None:
        if self.tpm_dir is None:
            return
        self.tpm_dir.mkdir(parents=True, exist_ok=True)
        sock = self.run / "swtpm.sock"
        sock.unlink(missing_ok=True)
        errors = self.out / "swtpm.stderr"
        with open(errors, "ab") as handle:
            self.swtpm = subprocess.Popen(
                ["swtpm", "socket", "--tpm2", "--tpmstate", f"dir={self.tpm_dir}", "--ctrl", f"type=unixio,path={sock}",
                 "--terminate", "--log", f"file={self.out / 'swtpm.log'},level=1"],
                stdout=handle, stderr=handle)
        (self.run / "swtpm.pid").write_text(f"{self.swtpm.pid}\n")     # ci/cleanup.py finds it by this
        deadline = time.time() + 10
        while not sock.exists() and time.time() < deadline and self.swtpm.poll() is None:
            time.sleep(0.1)
        if not sock.exists():
            # Run 43782185137: the socket never appeared and QEMU could not connect. Say why.
            denied = subprocess.run(["sudo", "dmesg"], capture_output=True, text=True).stdout
            denied = [line for line in denied.splitlines() if "apparmor" in line.lower() and "swtpm" in line.lower()]
            raise RuntimeError(f"swtpm did not create its socket (exit {self.swtpm.poll()}): "
                               f"{errors.read_text(errors='replace')[-400:]} | AppArmor: {denied[-3:]}")
        self.cfg["tpm_socket"] = str(sock)

    def start(self) -> None:
        sets = qemu.HYPERV_SETS if self.cfg.get("hyperv_auto") else [self.cfg.get("hyperv", [])]
        last_error = ""
        for flags in sets:
            for stale in ("qmp.sock", "serial.sock", "serial2.sock"):
                (self.run / stale).unlink(missing_ok=True)
            self._start_tpm()
            cfg = dict(self.cfg, hyperv=flags)
            if not flags:
                cfg["balloon"] = False          # Hyper-V's memory device needs its bus, which needs these
            arguments = qemu.build(cfg)
            # `nice` execs QEMU: the PID stays QEMU's own.
            niced = shutil.which("nice") is not None
            command = (["nice", "-n", str(QEMU_NICE)] if niced else []) + arguments
            (self.out / "qemu-command.txt").write_text(" ".join(command) + "\n")
            log = open(self.out / "qemu.log", "ab")
            self.process = subprocess.Popen(command, stdout=log, stderr=log, start_new_session=True)
            self.started = time.time()
            self.exited_at = None
            (self.run / "qemu.pid").write_text(f"{self.process.pid}\n")    # ci/cleanup.py finds it by this
            # The out-of-memory score is written at once: it belongs to the process and survives the exec.
            self.oom = raise_oom_score(self.process.pid)
            self.oom["nice_at_popen"] = read_priority(self.process.pid)    # still `nice` itself, usually
            # The control socket as early as it appears (report 5.20): a guest whose firmware resets it within its
            # first seconds ends QEMU under -no-reboot, and QEMU's SHUTDOWN event (reason "guest-reset") reaches
            # only a client already connected. Before, the socket was connected after the 3 s below, and such an
            # exit read as "QEMU did not start".
            self.qmp = self._connect_qmp_early()
            time.sleep(max(0.0, 3 - (time.time() - self.started)))
            if self.process.poll() is not None and self.qmp is not None and self.exit_reason() == "guest-reset":
                # It started, and the guest (its firmware) asked for a restart at once: not a failed start.
                self.hyperv_used, self.cfg, self.early_exit = flags, cfg, {
                    "after_s": round((self.exited_at or time.time()) - self.started, 1), "reason": "guest-reset"}
                break
            if self.process.poll() is None:
                # Now QEMU has started: its priority, and its name to show that QEMU (not `nice`) was read.
                now = read_priority(self.process.pid)
                self.oom.update(now, nice_asked=QEMU_NICE if niced else 0,
                                read_after_s=round(time.time() - self.started, 1))
                self.oom["nice_ok"] = (now["nice"] == self.oom["nice_asked"]
                                       and str(now["process_name"] or "").startswith("qemu"))
                self.hyperv_used = flags
                self.cfg = cfg
                LIVE.append(self)
                break
            last_error = (self.out / "qemu.log").read_text(errors="replace")[-600:]
            if self.qmp is not None:
                self.qmp.close()
                self.qmp = None
            self._stop_tpm()
        else:
            raise RuntimeError(f"QEMU did not start: {last_error}")
        if self.early_exit:
            self._stop_tpm()                    # ended already: no agent to connect to (exit_reason says why)
            return
        if self.qmp is None:
            self.qmp = Qmp(self.cfg["qmp"], timeout=60)
        self.agent.connect()
        if self.agent2 is not None:
            self.agent2.connect()

    def _connect_qmp_early(self, within: float = 3.0):
        """The control socket, connected as soon as QEMU has made it (at most `within` seconds), or None."""
        path = pathlib.Path(self.cfg["qmp"])
        deadline = time.time() + within
        while time.time() < deadline and self.process.poll() is None and not path.exists():
            threading.Event().wait(0.05)
        if not path.exists():
            return None
        try:
            return Qmp(str(path), timeout=60)
        except (QmpError, OSError, ValueError):
            # QEMU ended while it was greeting (a reset or a refused argument): the greeting is read outside
            # Qmp's own error handling, and a reset connection must not end the phase here.
            return None

    def alive(self) -> bool:
        if self.process is None:
            return False
        if self.process.poll() is None:
            return True
        if self.exited_at is None:
            self.exited_at = time.time()
        return False

    def wait_exit(self, timeout: float) -> bool:
        deadline = time.time() + bounded(timeout)
        while time.time() < deadline:
            if not self.alive():
                self._after_exit()
                return True
            time.sleep(0.5)
        return False

    def kill(self) -> None:
        """A power cut for this machine."""
        if self.process is not None and self.process.poll() is None:
            self.process.send_signal(signal.SIGKILL)
            self.process.wait()
            self.exited_at = time.time()
        self._after_exit()

    def _stop_tpm(self) -> None:
        if self.swtpm is not None:
            try:
                self.swtpm.terminate()
                self.swtpm.wait(timeout=10)
            except (OSError, subprocess.TimeoutExpired):
                self.swtpm.kill()
            self.swtpm = None

    def exit_event(self) -> dict | None:
        """QEMU's SHUTDOWN event's data, verbatim ({"guest": bool, "reason": ShutdownCause}), once it ended; None
        while it runs and when it sent none (a power cut: SIGKILL)."""
        if self.alive():
            return None
        self._drain_events()
        for event in reversed(self.exit_events):
            if event.get("event") == "SHUTDOWN":
                return dict(event.get("data") or {}, timestamp=event.get("timestamp"))
        return None

    def exit_reason(self) -> str | None:
        """Why QEMU ended, by its SHUTDOWN event's `reason` (QEMU 8.2's ShutdownCause, qapi/run-state.json:
        'guest-shutdown' (Windows powered off), 'guest-reset' ("Guest reset request, and command line turns that
        into a shutdown": -no-reboot), 'guest-panic', 'host-signal', ...), verbatim; None while it runs and when
        it sent none (a power cut: SIGKILL)."""
        event = self.exit_event()
        if event is None:
            return None
        return str(event.get("reason") or "not given")

    def _drain_events(self) -> None:
        if self.qmp is not None and not self.alive():
            self.exit_events = self.qmp.drain()

    def _after_exit(self) -> None:
        if self in LIVE:
            LIVE.remove(self)
        for name in ("qemu.pid", "swtpm.pid"):
            (self.run / name).unlink(missing_ok=True)
        if self.qmp is not None:
            self._drain_events()
            self.qmp.close()
            self.qmp = None
        for agent in self.agents:
            agent.close()
        self._stop_tpm()

    # -- looking and acting ------------------------------------------------

    def screenshot(self, tag: str, keep: bool = True) -> tuple[pathlib.Path | None, str]:
        """A picture of the screen and the text read from it."""
        self.last_shot = {}
        if self.qmp is None:
            return None, ""
        self.shots += 1
        path = self.out / f"screen-{self.shots:03d}-{tag}.png"
        started = time.time()
        try:
            self.qmp.command("screendump", filename=str(path), format="png")
        except QmpError:
            try:
                raw = path.with_suffix(".ppm")
                self.qmp.command("screendump", filename=str(raw))
                from PIL import Image
                Image.open(raw).save(path)
                raw.unlink()
            except Exception:  # noqa: BLE001
                return None, ""
        read_at = time.time()
        text = ""
        try:
            done = subprocess.run(OCR_PREFIX + ["tesseract", str(path), "stdout", "--psm", "6"], capture_output=True,
                                  text=True, timeout=30, env=dict(os.environ, OMP_THREAD_LIMIT="1"))
            text = " ".join(done.stdout.split())[:700]
        except (OSError, subprocess.TimeoutExpired):
            pass
        # What one look cost (ci/watchdog.EarlyScreens records it with every early sample).
        self.last_shot = {"grab_s": round(read_at - started, 3), "ocr_s": round(time.time() - read_at, 3)}
        if not keep:
            path.unlink(missing_ok=True)
            return None, text
        return path, text

    def key(self, name: str) -> None:
        if self.qmp is not None:
            try:
                self.qmp.command("send-key", keys=[{"type": "qcode", "data": name}])
            except QmpError:
                pass

    def click(self, x: int, y: int, width: int, height: int, button: str = "left") -> None:
        """Move the absolute pointer to a pixel of the guest's screen and click."""
        events = [
            {"type": "abs", "data": {"axis": "x", "value": int(x * 32767 / max(1, width - 1))}},
            {"type": "abs", "data": {"axis": "y", "value": int(y * 32767 / max(1, height - 1))}},
        ]
        self.qmp.command("input-send-event", events=events)
        time.sleep(0.15)
        self.qmp.command("input-send-event", events=[{"type": "btn", "data": {"down": True, "button": button}}])
        time.sleep(0.08)
        self.qmp.command("input-send-event", events=[{"type": "btn", "data": {"down": False, "button": button}}])

    def rss_mb(self) -> float | None:
        try:
            for line in pathlib.Path(f"/proc/{self.process.pid}/status").read_text().splitlines():
                if line.startswith("VmRSS:"):
                    return round(int(line.split()[1]) / 1024, 1)
        except (OSError, AttributeError):
            pass
        return None

    def cpu_seconds(self) -> float | None:
        """CPU time of the QEMU process (user + system; the guest's processors run in its threads)."""
        try:
            stat = pathlib.Path(f"/proc/{self.process.pid}/stat").read_text()
            fields = stat[stat.rindex(")") + 2:].split()       # fields[0] is field 3 (state)
            return round((int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK"), 2)
        except (OSError, AttributeError, ValueError, IndexError):
            return None

    def seconds(self) -> float:
        return round(time.time() - self.started, 1)
