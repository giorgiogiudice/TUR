# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Say outside the runner what the experiment is doing, and keep a host monitor in the evidence.

Run 48440550631 (10 December 2026) lost its runner about an hour into the single long
Experiment step: "The hosted runner lost communication with the server." No later step
ran, nothing was uploaded and the log could not be fetched. So, while a phase runs:

  heartbeat  every BEAT_SECONDS: one line, printed and written into ONE GitHub check run
             on the commit ("exp-dualrun heartbeat", created completed/neutral so that it
             never blocks or looks pending, then updated in place: output.title is the
             latest line, output.summary the last SUMMARY_LINES). A check run lives on
             GitHub's side, so the last line before a lost runner survives it. Each phase is
             a new process: the last CARRY_LINES lines of the phases before are handed in
             (`history`, redacted again on the way in), so that the summary after a lost
             runner shows the trail across phases, not only the phase that was running.
  monitor    every MONITOR_SECONDS: one JSON line appended to OUT/host-monitor.jsonl
             (the same numbers, the kernel's new messages, pressure stall figures, steal
             time). It is uploaded after every phase.

Best effort, never in the way: everything runs in one daemon thread (it ends with the
process), every call has a short timeout, and every exception is swallowed and
counted. Without GITHUB_TOKEN, GITHUB_REPOSITORY or GITHUB_SHA the heartbeat only
prints. Nothing secret is reported: the token is never put in a line, and every
string given as a secret (the Windows password) is replaced by *** in every line,
title, summary and monitor record. Standard library only.
"""

from __future__ import annotations

import json
import os
import pathlib
import re
import shutil
import subprocess
import threading
import time
import urllib.request

BEAT_SECONDS = 120
MONITOR_SECONDS = 30
API_TIMEOUT = 8
DMESG_TIMEOUT = 4
CHECK_NAME = "exp-dualrun heartbeat"
SUMMARY_LINES = 60
CARRY_LINES = 40         # lines handed from one phase to the next (ci/experiment.py keeps them in its state file)
SCREEN_CHARS = 100
KERNEL_LINE_CHARS = 300

# None: urllib's own opener. Tests put an object with .open(request, timeout=...) here.
OPENER = None
# None: subprocess.run (for dmesg). Tests put a stand-in here.
RUN = None

_STAMP = re.compile(r"^\[\s*(\d+\.\d+)\]")
# KVM's report of model-specific registers it ignored (ignore_msrs=1): routine noise, counted apart.
_MSR = re.compile(r"ignored (rd|wr)msr|unhandled (rd|wr)msr", re.I)
# What would name a cause: the out-of-memory killer, hung or locked-up processors, kernel bugs, I/O errors.
_ALARM = re.compile(r"out of memory|oom-kill|oom_reaper|killed process|hung_task|blocked for more than"
                    r"|soft lockup|hard lockup|rcu.{0,20}stall|\bbug:|oops|general protection|call trace"
                    r"|i/o error|no space left|kvm.{0,40}(fail|error|emulation)", re.I)


def _read(path: pathlib.Path) -> str | None:
    try:
        return path.read_text()
    except OSError:
        return None


def meminfo(proc: pathlib.Path) -> dict:
    out = {}
    for line in (_read(proc / "meminfo") or "").splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[1].isdigit():
            out[parts[0].rstrip(":")] = int(parts[1])         # kB
    return out


def pressure(proc: pathlib.Path) -> dict:
    """Pressure stall information (avg10, percent of time some/all tasks waited), where the kernel has it."""
    out = {}
    for kind in ("cpu", "memory", "io"):
        for line in (_read(proc / "pressure" / kind) or "").splitlines():
            parts = line.split()
            if parts and parts[0] in ("some", "full"):
                for field in parts[1:]:
                    if field.startswith("avg10="):
                        try:
                            out[f"{kind}_{parts[0]}10"] = float(field[6:])
                        except ValueError:
                            pass
    return out


def cpu_totals(proc: pathlib.Path) -> tuple[int, int] | None:
    """(all jiffies, steal jiffies) of the host's processors, from /proc/stat."""
    for line in (_read(proc / "stat") or "").splitlines():
        if line.startswith("cpu "):
            values = [int(v) for v in line.split()[1:] if v.isdigit()]
            if len(values) >= 8:
                return sum(values[:8]), values[7]
    return None


def process_ticks(proc: pathlib.Path, pid: int) -> int | None:
    stat = _read(proc / str(pid) / "stat")
    if not stat:
        return None
    try:
        fields = stat[stat.rindex(")") + 2:].split()
        return int(fields[11]) + int(fields[12])
    except (ValueError, IndexError):
        return None


def thread_ticks(proc: pathlib.Path, pid: int) -> dict[str, int]:
    """Processor time (user + system jiffies) of each of a process's threads, by thread name (QEMU names its
    virtual processors' threads "CPU 0/KVM", "CPU 1/KVM", ...); threads of the same name are added up."""
    out: dict[str, int] = {}
    try:
        tasks = list((proc / str(pid) / "task").iterdir())
    except OSError:
        return out
    for task in tasks:
        stat = _read(task / "stat")
        if not stat:
            continue
        try:
            name = stat[stat.index("(") + 1:stat.rindex(")")]
            fields = stat[stat.rindex(")") + 2:].split()
            out[name] = out.get(name, 0) + int(fields[11]) + int(fields[12])
        except (ValueError, IndexError):
            continue
    return out


def host_line(proc: pathlib.Path = pathlib.Path("/proc")) -> str:
    """The host in one line: processor model, kernel, whether it is itself a virtual machine and which hardware
    virtualisation it offers (report 5.22: the `states` failures of run 48674813843 came on an AMD host)."""
    info = _read(proc / "cpuinfo") or ""
    model = next((line.split(":", 1)[1].strip() for line in info.splitlines() if line.startswith("model name")), "?")
    flags = set(next((line.split(":", 1)[1].split() for line in info.splitlines() if line.startswith("flags")), []))
    shown = [f for f in ("hypervisor", "vmx", "svm", "x2apic", "tsc_deadline_timer", "constant_tsc", "nonstop_tsc",
                         "invtsc", "npt", "ept", "avic", "vgif") if f in flags]
    return f"{model}, {os.cpu_count()} processors, kernel {os.uname().release}, flags: {' '.join(shown) or '-'}"


def process_rss_mib(proc: pathlib.Path, pid: int) -> float | None:
    for line in (_read(proc / str(pid) / "status") or "").splitlines():
        if line.startswith("VmRSS:"):
            try:
                return round(int(line.split()[1]) / 1024, 1)
            except (ValueError, IndexError):
                return None
    return None


def allocated_gib(paths) -> float | None:
    total, any_file = 0, False
    for path in paths:
        try:
            info = os.stat(path)
        except (OSError, TypeError):
            continue
        if os.path.isfile(path):
            total += info.st_blocks * 512
            any_file = True
    return round(total / 1024 ** 3, 2) if any_file else None


def free_gib(path) -> float | None:
    try:
        return round(shutil.disk_usage(path).free / 1024 ** 3, 1)
    except (OSError, TypeError):
        return None


def _num(value, digits: int = 1) -> str:
    if value is None:
        return "-"
    if isinstance(value, float):
        return f"{value:.{digits}f}"
    return str(value)


def format_line(sample: dict) -> str:
    """One heartbeat line: the fields in a fixed order, '-' for what could not be read."""
    share = sample.get("qemu_cpu_share")
    screen = " ".join(str(sample.get("screen") or "").split())[:SCREEN_CHARS]
    return (f"{sample.get('utc', '-')} {sample.get('phase', '-')}: {sample.get('doing') or '-'}"
            f" | vm {_num(sample.get('vm_s'), 0)} s"
            f" | image {_num(sample.get('image_gib'))} GiB"
            f" | qemu {_num(None if share is None else share * 100, 0)}% cpu, {_num(sample.get('qemu_rss_mib'), 0)} MiB"
            f" | host avail {_num(sample.get('mem_available_gib'))} GiB, swap {_num(sample.get('swap_used_gib'))} GiB,"
            f" load {_num(sample.get('load1'), 2)}"
            f" | free {_num(sample.get('free_work_gib'))} GiB work, {_num(sample.get('free_root_gib'))} GiB /"
            f" | screen: {screen}")


class Heartbeat:
    """One per phase invocation. The main thread only sets attributes; the thread does all the work."""

    def __init__(self, phase: str, out: pathlib.Path, work: pathlib.Path, *, image=None,
                 check_run_id: int | None = None, env: dict | None = None, secrets=(),
                 machine=None, proc: str | pathlib.Path = "/proc", clock=time.time, run=None,
                 beat_seconds: float | None = None, monitor_seconds: float | None = None, echo: bool = True,
                 history=()):
        env = os.environ if env is None else env
        self.phase = phase
        self.out = pathlib.Path(out)
        self.work = pathlib.Path(work)
        self.image = image                       # the disk image's path (its allocation is reported)
        self.machine = machine or (lambda: None)  # callable: the running winvm.Machine, or None
        self.proc = pathlib.Path(proc)
        self.clock = clock
        self.run = run or RUN or subprocess.run
        self.beat_seconds = BEAT_SECONDS if beat_seconds is None else beat_seconds
        self.monitor_seconds = MONITOR_SECONDS if monitor_seconds is None else monitor_seconds
        self.echo = echo
        self.token = env.get("GITHUB_TOKEN", "")
        self.repo = env.get("GITHUB_REPOSITORY", "")
        self.sha = env.get("GITHUB_SHA", "")
        self.api_url = (env.get("GITHUB_API_URL") or "https://api.github.com").rstrip("/")
        self.enabled = bool(self.token and self.repo and self.sha)
        self.secrets = [s for s in [*secrets, self.token] if s and len(s) >= 4]
        self.check_run_id = check_run_id
        self.doing = "starting"
        self.screen = ""
        self.progress = ""                      # one line kept at the head of the check run (the matrix's outcomes)
        # The earlier phases' lines (already redacted when written; redacted again, they may come from a file).
        self.history: list[str] = [self.redact(str(line)) for line in list(history or [])][-CARRY_LINES:]
        self.alarm = ""                         # the newest kernel line that names a cause, since this phase began
        self.errors = 0
        self.api_calls = 0
        self.api_accepted = 0
        self.last_api = "not tried" if self.enabled else "print only (no token, repository or commit)"
        self._prev_qemu: tuple | None = None    # (pid, ticks, wall)
        self._prev_threads: tuple | None = None  # (pid, {thread: ticks}, wall)
        try:
            self.host = host_line(self.proc)
        except Exception:  # noqa: BLE001
            self.host = "not read"
        self._prev_cpu: tuple | None = None     # (all jiffies, steal jiffies)
        self._dmesg_argv: list[str] | None = None
        self._dmesg_last: float | None = None
        self._stop = threading.Event()
        self._final: str | None = None
        self._thread: threading.Thread | None = None

    # -- what the main thread calls ------------------------------------------

    def note(self, doing: str | None = None, screen: str | None = None) -> None:
        if doing is not None:
            self.doing = " ".join(str(doing).split())[:90]
        if screen is not None:
            self.screen = str(screen)

    def start(self) -> None:
        self._thread = threading.Thread(target=self._loop, name="heartbeat", daemon=True)
        self._thread.start()

    def stop(self, final: str | None = None, wait: float = API_TIMEOUT + DMESG_TIMEOUT + 4) -> None:
        """Ask for a last line (`final` as what it is doing) and wait for it, at most `wait` seconds."""
        self._final = final
        self._stop.set()
        if self._thread is not None:
            self._thread.join(timeout=wait)

    def self_test(self) -> dict:
        """One sample, one monitor line and one beat, now, in this thread (ci/preflight.py)."""
        sample = self.sample()
        self.monitor(sample)
        self.beat(sample)
        return {"line": self.history[-1] if self.history else None, "api": self.last_api,
                "check_run_id": self.check_run_id, "enabled": self.enabled, "errors": self.errors,
                "monitor_sample": {k: v for k, v in sample.items() if k != "screen"}}

    # -- the thread ----------------------------------------------------------

    def _loop(self) -> None:
        last_beat = None
        while True:
            try:
                sample = self.sample()
                self.monitor(sample)
                now = self.clock()
                if last_beat is None or now - last_beat >= self.beat_seconds:
                    self.beat(sample)
                    last_beat = now
            except Exception:  # noqa: BLE001  (never let the thread die from a reading)
                self.errors += 1
            if self._stop.wait(self.monitor_seconds):
                break
        try:
            if self._final is not None:
                self.note(doing=self._final)
            sample = self.sample()
            self.monitor(sample)
            self.beat(sample)
        except Exception:  # noqa: BLE001
            self.errors += 1

    def carried(self) -> list[str]:
        """The lines to hand to the next phase."""
        return list(self.history[-CARRY_LINES:])

    def redact(self, text: str) -> str:
        for secret in self.secrets:
            text = text.replace(secret, "***")
        return text

    def sample(self) -> dict:
        """The numbers of this moment. Never raises; what cannot be read is None."""
        now = self.clock()
        sample: dict = {"utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(now)), "t": round(now, 1),
                        "phase": self.phase, "doing": self.doing}
        try:
            machine = self.machine()
        except Exception:  # noqa: BLE001
            machine = None
        pid = None
        try:
            if machine is not None and machine.process is not None and machine.process.poll() is None:
                pid = machine.process.pid
                sample["vm_s"] = round(now - machine.started)
        except Exception:  # noqa: BLE001
            self.errors += 1
        sample["qemu_pid"] = pid
        images = [self.image] if self.image else []
        try:
            disk = (machine.cfg or {}).get("disk") or {} if machine is not None else {}
            if disk.get("format") == "qcow2":
                images.append(disk.get("path"))
        except Exception:  # noqa: BLE001
            pass
        sample["image_gib"] = allocated_gib(images)
        if pid is not None:
            ticks = process_ticks(self.proc, pid)
            sample["qemu_rss_mib"] = process_rss_mib(self.proc, pid)
            if ticks is not None:
                previous = self._prev_qemu
                if previous and previous[0] == pid and now > previous[2]:
                    sample["qemu_cpu_share"] = round((ticks - previous[1]) / _hz() / (now - previous[2]), 3)
                self._prev_qemu = (pid, ticks, now)
                sample["qemu_cpu_s"] = round(ticks / _hz(), 2)
            # Per thread (report 5.22): each virtual processor's time, cumulative and its share since the last
            # sample, so that "idle" and "busy" are visible per phase of a wait; the other threads together.
            threads = thread_ticks(self.proc, pid)
            if threads:
                vcpus = {name: value for name, value in threads.items() if name.startswith("CPU ")}
                sample["qemu_vcpu_s"] = {name: round(value / _hz(), 2) for name, value in sorted(vcpus.items())}
                sample["qemu_other_threads_s"] = round(sum(v for n, v in threads.items() if n not in vcpus) / _hz(), 2)
                previous = self._prev_threads
                if previous and previous[0] == pid and now > previous[2]:
                    sample["qemu_vcpu_share"] = {
                        name: round((value - previous[1].get(name, 0)) / _hz() / (now - previous[2]), 3)
                        for name, value in sorted(vcpus.items())}
                self._prev_threads = (pid, threads, now)
        info = meminfo(self.proc)
        if "MemAvailable" in info:
            sample["mem_available_gib"] = round(info["MemAvailable"] / 1024 ** 2, 2)
        if "SwapTotal" in info and "SwapFree" in info:
            sample["swap_used_gib"] = round((info["SwapTotal"] - info["SwapFree"]) / 1024 ** 2, 2)
        try:
            sample["load1"] = float((_read(self.proc / "loadavg") or "").split()[0])
        except (ValueError, IndexError):
            pass
        sample["free_work_gib"] = free_gib(self.work)
        sample["free_root_gib"] = free_gib("/")
        totals = cpu_totals(self.proc)
        if totals:
            if self._prev_cpu and totals[0] > self._prev_cpu[0]:
                sample["host_steal_pct"] = round(100 * (totals[1] - self._prev_cpu[1]) / (totals[0] - self._prev_cpu[0]), 1)
            self._prev_cpu = totals
        sample.update(pressure(self.proc))
        sample["screen"] = self.screen
        return sample

    def kernel(self) -> dict:
        """New kernel messages since the last call: how many, the last three, and any that name a cause."""
        lines = None
        for argv in ([self._dmesg_argv] if self._dmesg_argv else [["dmesg"], ["sudo", "-n", "dmesg"]]):
            try:
                done = self.run(argv, capture_output=True, text=True, timeout=DMESG_TIMEOUT)
            except Exception:  # noqa: BLE001  (missing program, timeout)
                continue
            if done.returncode == 0 and done.stdout:
                self._dmesg_argv = argv
                lines = done.stdout.splitlines()
                break
        if lines is None:
            return {"dmesg": "not readable"}
        stamps = []
        for line in lines:
            match = _STAMP.match(line)
            stamps.append(float(match.group(1)) if match else None)
        if self._dmesg_last is None:
            new = lines
        else:
            new = [line for line, stamp in zip(lines, stamps) if stamp is not None and stamp > self._dmesg_last]
        known = [stamp for stamp in stamps if stamp is not None]
        if known:
            self._dmesg_last = max(known + ([self._dmesg_last] if self._dmesg_last is not None else []))
        msr = [line for line in new if _MSR.search(line)]
        other = [line for line in new if not _MSR.search(line)]
        return {"dmesg_new": len(new), "dmesg_msr_new": len(msr),
                "dmesg_last": [self.redact(line)[:KERNEL_LINE_CHARS] for line in other[-3:]],
                "dmesg_alarm": [self.redact(line)[:KERNEL_LINE_CHARS] for line in other if _ALARM.search(line)][-5:]}

    def monitor(self, sample: dict) -> None:
        try:
            record = dict(sample)
            record["screen"] = self.redact(" ".join(str(record.get("screen") or "").split())[:200])
            first = self._dmesg_last is None    # the first reading holds the whole boot log: not news
            kernel = self.kernel()
            record.update(kernel)
            if not first and kernel.get("dmesg_alarm"):
                self.alarm = kernel["dmesg_alarm"][-1][:160]
            record["heartbeat_errors"] = self.errors
            if first:
                record["host"] = self.host              # once per phase, with the first sample
            record["api"] = self.last_api
            with open(self.out / "host-monitor.jsonl", "a") as handle:
                handle.write(self.redact(json.dumps(record, default=str)) + "\n")
        except Exception:  # noqa: BLE001
            self.errors += 1

    def beat(self, sample: dict) -> None:
        try:
            # The kernel's newest alarming line goes out with the line: host-monitor.jsonl dies with a lost runner.
            line = self.redact(format_line(sample) + (f" | kernel: {self.alarm}" if self.alarm else ""))
        except Exception:  # noqa: BLE001
            self.errors += 1
            return
        self.history = (self.history + [line])[-SUMMARY_LINES:]
        if self.echo:
            try:
                print(f"heartbeat {line}", flush=True)
            except Exception:  # noqa: BLE001
                self.errors += 1
        self.publish()

    # -- GitHub --------------------------------------------------------------

    def _api(self, method: str, path: str, body: dict) -> dict:
        request = urllib.request.Request(
            f"{self.api_url}{path}", data=json.dumps(body).encode(), method=method,
            headers={"Authorization": f"Bearer {self.token}", "Accept": "application/vnd.github+json",
                     "X-GitHub-Api-Version": "2022-11-28", "Content-Type": "application/json",
                     "User-Agent": "tur-dualrun-heartbeat"})
        opener = OPENER or urllib.request.build_opener()
        with opener.open(request, timeout=API_TIMEOUT) as response:
            data = response.read()
        return json.loads(data or b"{}")

    def publish(self) -> None:
        if not self.enabled or not self.history:
            return
        output = {"title": (("KERNEL: " + self.alarm[:60] + " | ") if self.alarm else "") + self.history[-1][:200],
                  "summary": "Latest first line is the title. Written by ci/heartbeat.py; times are UTC.\n\n"
                             + f"Host: {self.redact(self.host)}\n\n"
                             + (f"{self.redact(self.progress)[:600]}\n\n" if self.progress else "") + "```text\n"
                             + "\n".join(self.history[-SUMMARY_LINES:]) + "\n```\n"}
        self.api_calls += 1
        try:
            if self.check_run_id is None:
                value = self._api("POST", f"/repos/{self.repo}/check-runs", {
                    "name": CHECK_NAME, "head_sha": self.sha, "status": "completed", "conclusion": "neutral",
                    "completed_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(self.clock())),
                    "output": output})
                self.check_run_id = int(value["id"])
            else:
                self._api("PATCH", f"/repos/{self.repo}/check-runs/{int(self.check_run_id)}", {"output": output})
            self.api_accepted += 1
            self.last_api = "accepted"
        except Exception as error:  # noqa: BLE001
            self.errors += 1
            code = getattr(error, "code", None)
            self.last_api = self.redact(f"{type(error).__name__}" + (f" {code}" if code else "")
                                        + f": {str(getattr(error, 'reason', '') or error)[:120]}")


def _hz() -> int:
    try:
        return os.sysconf("SC_CLK_TCK")
    except (ValueError, OSError, AttributeError):
        return 100
