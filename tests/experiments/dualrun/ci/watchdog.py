# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""Tell a slow Windows start from a dead one, and stop waiting for a dead one.

Every minute while the harness waits for TUR's agent (the unattended
installation, and every later start), one sample is taken and appended to
the start's `timeline.jsonl`:

  t            seconds since QEMU started
  disk_bytes   bytes allocated in the disk image(s) (the image is sparse, so
               this grows only when Windows writes somewhere new)
  cpu_s        CPU seconds of the QEMU process (the guest's processors run
               in its threads, so this is the guest's work plus QEMU's)
  screen       SHA-256 of the screen's pixels (identical pictures, same value)
  text         what tesseract reads on the screen (the first 200 characters)
  free_bytes   free space on the work disk

`decide()` is the whole decision, a pure function of the timeline, so it is
tested on synthetic timelines (ci/test_watchdog.py). It says "dead" when:

  disk-full        the work disk has less than 1 GiB free (QEMU would pause
                   the guest at the first failed write);
  dead-end-screen  the screen text matches a known dead end in several
                   consecutive samples (firmware with nothing to start, a
                   Setup error, Setup asking a question the answer file
                   should have answered, a stop error, Windows' recovery);
  idle             for IDLE_MINUTES the disk has not grown by 64 MiB and the
                   QEMU process used less than a quarter of one processor;
  frozen-screen    for FROZEN_MINUTES the screen has been pixel-identical
                   and the disk has not grown by 64 MiB.

Why 12 minutes (an estimate, not a measurement: no Windows has been
installed by this harness yet). The phases of an unattended Setup are:
WinPE copies and expands the image (disk grows by gigabytes, processors
busy); "Getting devices ready" and the specialize pass (processors busy
detecting devices, registry written); OOBE with a spinner (the screen
changes every sample); first sign-in ("Hi", "This might take several
minutes", animated) and the first-logon command, after which the agent
speaks. The quietest plausible phase is OOBE waiting for network timeouts
with no route to the Internet: a few minutes, with a spinner on screen. A
phase that writes nothing new to disk and uses under a quarter of a
processor for 12 minutes, or keeps a frozen screen for 12 minutes while
writing nothing, is not one of these; a Setup error dialog, a firmware
screen or a missed "press any key to boot from CD" is. A dead end that the
screen text recognises is stopped after two to three minutes; the rest after
12. A false "dead" costs a run; a missed one costs at most the installation
limit (`--install-minutes`), so the thresholds lean towards waiting.
"""

from __future__ import annotations

import hashlib
import json
import pathlib
import re
import shutil
import time

MIB = 1024 * 1024
GIB = 1024 * MIB

DEFAULTS = {
    "idle_minutes": 12,          # disk and processor both quiet this long: dead
    "frozen_minutes": 12,        # the same picture and a quiet disk this long: dead
    "cpu_idle_share": 0.25,      # "quiet processor": under a quarter of one host processor on average
    "disk_quiet_bytes": 64 * MIB,
    "min_free_bytes": 1 * GIB,
}

# (name, pattern over the lower-cased screen text, consecutive samples needed, what it means)
DEAD_ENDS = [
    ("firmware-no-boot",
     r"no bootable (option|device)|boot manager menu|uefi interactive shell|\bshell>",
     2, "the firmware found nothing to start (a missed 'press any key to boot from CD', or an empty disk)"),
    ("setup-error",
     r"windows (setup )?could not|windows installation encountered an unexpected error"
     r"|restarted unexpectedly or encountered an unexpected error|windows cannot (read|find|install|locate|parse|process)"
     r"|a media driver your computer needs is missing|this pc can.?t run windows|cannot be installed to this",
     2, "Windows Setup shows an error and waits for someone to press OK"),
    ("setup-asks",
     r"where do you want to install windows|select the operating system you want to install|load driver"
     r"|enter (your )?product key",
     3, "Windows Setup asks a question the answer file should have answered"),
    ("stop-error",
     r"your (device|pc) ran into a problem|stop code|inaccessible.boot.device",
     2, "Windows stopped with an error screen, and is still on it a minute later (or is in a loop)"),
    ("resume-failed",
     r"windows resume loader|delete restoration data|attempt to resume again"
     r"|resume the system from its previous location",
     2, "Windows' resume loader could not resume a saved session and waits for someone to choose"),
    ("recovery",
     r"automatic repair|preparing automatic repair|choose an option|startup repair|diagnosing your pc"
     r"|windows didn.?t load correctly",
     2, "Windows is in its recovery environment"),
    ("desktop-no-agent",
     r"recycle bin",
     8, "Windows' desktop has been on screen for eight minutes and TUR's agent never spoke"),
]
_COMPILED = [(name, re.compile(pattern), need, meaning) for name, pattern, need, meaning in DEAD_ENDS]

# What counts as a repair or recovery screen in the early screen samples of every start (every
# EARLY_EVERY_S seconds for the first EARLY_FOR_S seconds; ci/experiment.py). Matched on the lower-cased
# text tesseract reads; one sample is enough (it is recorded, never a reason to stop). The first three
# names and their texts are the dead ends above, widened by the texts of Windows' boot manager error and
# recovery screens; H1's kill counts those three (KILL_SCREENS). The last two are repairs that are not a
# recovery environment and are recorded only: Windows' disk check at start (autochk) and an update
# being undone.
REPAIR_SCREENS = [
    ("recovery",
     r"automatic repair|preparing automatic repair|choose an option|startup repair|diagnosing your pc"
     r"|windows didn.?t load correctly|(pc|device) needs to be repaired|windows failed to start"
     r"|recovery environment|advanced startup|troubleshoot|attempting repairs|repairing your pc"),
    ("stop-error", r"your (device|pc) ran into a problem|stop code|inaccessible.boot.device"),
    ("resume-failed",
     r"windows resume loader|delete restoration data|attempt to resume again|resume the system from its previous location"),
    ("disk-repair",
     r"scanning and repairing drive|repairing disk errors|checking file system|to skip disk checking|chkdsk is verifying"),
    ("undoing-changes", r"undoing changes|couldn.?t complete the (updates|features)"),
]
_REPAIR = [(name, re.compile(pattern)) for name, pattern in REPAIR_SCREENS]
KILL_SCREENS = {"recovery", "stop-error", "resume-failed"}
EARLY_EVERY_S = 5
EARLY_FOR_S = 90


def repair_match(text: str | None) -> str | None:
    """The name of the repair or recovery screen this text shows (REPAIR_SCREENS), or None."""
    lowered = (text or "").lower()
    for name, pattern in _REPAIR:
        if pattern.search(lowered):
            return name
    return None


# The firmware's own line naming the boot entry it starts (edk2's BdsDxe): `BdsDxe: loading Boot0003 "Windows
# Boot Manager" from HD(1,GPT,...)`, `BdsDxe: failed to load Boot00D0 "Fedora" from ...: Not Found`,
# `BdsDxe: starting Boot0003 ...`. Read leniently, because tesseract reads it imperfectly (run 48649937193:
# "BootO0D0" for Boot00D0, curly quotes): a letter that stands for a digit is read as that digit, and a number
# that is still not four hexadecimal digits is "not read", never guessed.
_FIRMWARE_LINE = re.compile(r"(?P<verb>failed\s*to\s*load|loading|starting)\s*:?\s*B[o0O]{2}t\s*"
                            r"(?P<number>[0-9A-Za-z|]{4})(?=(?P<rest>.{0,120}))", re.I | re.S)
_AS_DIGIT = str.maketrans("OoQIl|SsZz", "0001115522")
_QUOTED = re.compile(r"^\s*[\"“”'`]+\s*([^\"“”]{1,80}?)\s*[\"“”'`]")


def firmware_lines(text: str | None) -> list[dict]:
    """Every boot entry the firmware's lines in this screen text name, in order: {verb, number, description}."""
    found = []
    for match in _FIRMWARE_LINE.finditer(text or ""):
        number = match.group("number").translate(_AS_DIGIT).upper()
        verb = " ".join(match.group("verb").lower().split()).replace("failedto", "failed to").replace("toload", "to load")
        entry: dict = {"verb": "failed to load" if verb.startswith("failed") else verb, "raw": match.group(0)[:60]}
        if re.fullmatch(r"[0-9A-F]{4}", number):
            entry["number"] = number
        else:
            entry["not_read"] = f"the entry's number reads {match.group('number')!r}"
        quoted = _QUOTED.match(match.group("rest"))
        if quoted:
            entry["description"] = quoted.group(1).strip()
        found.append(entry)
    return found


def firmware_loaded(samples: list[dict] | None) -> dict:
    """The entry the firmware loaded at this start, from the FIRST early screen sample whose text names one
    (report 5.19: which entry a start went through). `loaded` is the first entry with "loading" or
    "starting"; `tried` every entry named in that sample, failed ones included."""
    samples = samples or []
    for sample in samples:
        lines = firmware_lines(sample.get("text"))
        if not lines:
            continue
        loaded = next((line for line in lines if line["verb"] in ("loading", "starting")), None)
        out = {"at_s": sample.get("t"), "tried": [f"{line['verb']} {line.get('number', '?')}" for line in lines]}
        if loaded is None:
            out["not_read"] = "the firmware's lines name no entry it loaded (only failed ones)"
        elif "number" not in loaded:
            out["not_read"] = loaded["not_read"]
        else:
            out.update(number=loaded["number"], description=loaded.get("description"))
        return out
    return {"not_read": f"no early screen sample names a boot entry ({len(samples)} samples)"}


def classify(text: str | None) -> str | None:
    """The name of the dead end this screen text shows, or None."""
    lowered = (text or "").lower()
    for name, pattern, _, _ in _COMPILED:
        if pattern.search(lowered):
            return name
    return None


def _window(timeline: list[dict], seconds: float) -> list[dict] | None:
    """The samples of the last `seconds` (from the newest sample at least that old), or None if too short."""
    last = timeline[-1]
    for index in range(len(timeline) - 1, -1, -1):
        if last["t"] - timeline[index]["t"] >= seconds:
            return timeline[index:]
    return None


def _disk_growth(window: list[dict]) -> int | None:
    values = [s.get("disk_bytes") for s in window]
    if any(v is None for v in values):
        return None
    return max(values) - values[0]


def decide(timeline: list[dict], params: dict | None = None) -> dict | None:
    """None to keep waiting, or a verdict {kind, reason, ...} to stop now."""
    p = dict(DEFAULTS, **(params or {}))
    if not timeline:
        return None
    last = timeline[-1]
    free = last.get("free_bytes")
    if free is not None and free < p["min_free_bytes"]:
        return {"kind": "disk-full", "at_s": last["t"],
                "reason": f"the work disk has {free / GIB:.1f} GiB free; QEMU pauses the guest at the first failed write"}

    name = classify(last.get("text"))
    if name:
        need, meaning = next((n, m) for k, _, n, m in _COMPILED if k == name)
        if len(timeline) >= need and all(classify(s.get("text")) == name for s in timeline[-need:]):
            return {"kind": "dead-end-screen", "pattern": name, "at_s": last["t"], "samples": need,
                    "text": (last.get("text") or "")[:200], "reason": meaning}

    window = _window(timeline, p["idle_minutes"] * 60)
    if window:
        grew = _disk_growth(window)
        first = window[0]
        span = last["t"] - first["t"]
        if grew is not None and first.get("cpu_s") is not None and last.get("cpu_s") is not None and span > 0:
            share = (last["cpu_s"] - first["cpu_s"]) / span
            if grew < p["disk_quiet_bytes"] and share < p["cpu_idle_share"]:
                return {"kind": "idle", "at_s": last["t"], "minutes": round(span / 60, 1),
                        "disk_growth_bytes": grew, "cpu_share": round(share, 3),
                        "reason": (f"for {span / 60:.0f} minutes the disk grew by {grew / MIB:.0f} MiB and QEMU used "
                                   f"{share:.0%} of one processor: nothing is happening")}

    window = _window(timeline, p["frozen_minutes"] * 60)
    if window:
        hashes = {s.get("screen") for s in window}
        grew = _disk_growth(window)
        if len(hashes) == 1 and None not in hashes and grew is not None and grew < p["disk_quiet_bytes"]:
            span = last["t"] - window[0]["t"]
            return {"kind": "frozen-screen", "at_s": last["t"], "minutes": round(span / 60, 1),
                    "disk_growth_bytes": grew, "text": (last.get("text") or "")[:200],
                    "reason": (f"the screen has been pixel-identical for {span / 60:.0f} minutes and the disk grew by "
                               f"{grew / MIB:.0f} MiB")}
    return None


def screen_hash(path: pathlib.Path | None) -> str | None:
    """SHA-256 of the picture's pixels (of the file if Pillow is missing)."""
    if path is None or not path.exists():
        return None
    try:
        from PIL import Image
        with Image.open(path) as image:
            return hashlib.sha256(image.convert("RGB").tobytes()).hexdigest()
    except Exception:  # noqa: BLE001
        return hashlib.sha256(path.read_bytes()).hexdigest()


def allocated(paths: list) -> int | None:
    total = 0
    for path in paths:
        try:
            total += pathlib.Path(path).stat().st_blocks * 512
        except (OSError, TypeError):
            return None
    return total


# -- no agent: a stalled start, or a running Windows whose agent is silent? (report 5.26, gap 4) --------------

STALLED = "stalled"
SILENT = "running, agent silent"
ENDED = "QEMU ended"
STALL_WINDOW_S = 90          # the screen must have been the same for this long: a clock on it would have moved
SAME_PLACE_BYTES = 256       # two program counters this close are the same loop
_CLOCK = re.compile(r"\b([01]?\d|2[0-3]):[0-5]\d\b")
_FIRMWARE_SCREEN = re.compile(r"bdsdxe|tianocore|start boot option", re.I)


def processors_moved(vcpus: dict | None) -> bool | None:
    """From the two register samples of ci/stallcpu.py: did any virtual processor change place, or go between
    halted and running? None when no processor has two readings. A loop of a few instructions is no movement."""
    known = False
    for positions in (vcpus or {}).values():
        if len(positions) < 2:
            continue
        first, last = positions[0], positions[-1]
        try:
            distance = abs(int(first["pc"], 16) - int(last["pc"], 16))
        except (KeyError, TypeError, ValueError):
            continue
        known = True
        if distance > SAME_PLACE_BYTES or first.get("hlt") != last.get("hlt"):
            return True
    return False if known else None


def processors_said(vcpus: dict | None) -> dict[str, str]:
    """Per virtual processor, in words, for the evidence (report 5.32): `processors_moved` is False for halted
    processors and for one that turns in a short loop at full load, and those are different stalls. For reading only:
    the judgement below does not use it."""
    said = {}
    for cpu, positions in (vcpus or {}).items():
        if len(positions) < 2:
            said[cpu] = "read once"
            continue
        first, last = positions[0], positions[-1]
        try:
            distance = abs(int(first["pc"], 16) - int(last["pc"], 16))
        except (KeyError, TypeError, ValueError):
            said[cpu] = "not read"
            continue
        if first.get("hlt") != last.get("hlt"):
            said[cpu] = "halted, then running" if first.get("hlt") else "running, then halted"
        elif distance > SAME_PLACE_BYTES:
            said[cpu] = "running, moved" if not first.get("hlt") else "halted at two places"
        else:
            said[cpu] = "halted" if first.get("hlt") else "running in a short loop"
    return said


def judge_silence(screens: list[dict], vcpus: dict | None = None, alive: bool = True) -> dict:
    """What a start without an answer from TUR's agent is: {"state", "evidence"}.

    `screens`: every look at the screen, {"t", "screen" (pixel hash), "text"}. A stall needs positive evidence: the
    screen unchanged over the last STALL_WINDOW_S, AND the processors in the same places in both samples, or the
    screen still the firmware's or a boot or recovery screen. Anything less is a running Windows whose agent is
    silent (run 51222898415: its desktop's clock went on for four minutes while the agent said nothing); what was
    missing is in the evidence."""
    if not alive:
        return {"state": ENDED, "evidence": {}}
    seen = sorted((s for s in screens if isinstance(s.get("t"), (int, float))), key=lambda s: s["t"])
    window = _window(seen, STALL_WINDOW_S) if seen else None
    unchanged = None
    if window and len(window) > 1 and all(s.get("screen") for s in window):
        unchanged = len({s["screen"][:16] for s in window}) == 1
    # The firmware's lines may have been read on an earlier look at the very same picture.
    texts = [str(s.get("text") or "") for s in seen if s.get("screen") and s["screen"][:16] == str(
        seen[-1].get("screen") or "")[:16]] if seen else []
    texts = texts or [str(seen[-1].get("text") or "")] if seen else []
    boot_screen = next((name for name in map(classify, texts) if name in (
        "firmware-no-boot", "stop-error", "resume-failed", "recovery")), None) or (
        "firmware" if any(firmware_lines(t) or _FIRMWARE_SCREEN.search(t) for t in texts) else None)
    clocks = []
    for s in seen:
        found = _CLOCK.search(str(s.get("text") or ""))
        if found and (not clocks or clocks[-1] != found.group(0)):
            clocks.append(found.group(0))
    moved = processors_moved(vcpus)
    evidence = {"screen_unchanged": unchanged, "window_s": round(seen[-1]["t"] - window[0]["t"], 1) if window else None,
                "looks": len(seen), "processors_moved": moved, "processors": processors_said(vcpus), "boot_screen": boot_screen,
                "clock_read": clocks[-6:] or None}
    stalled = unchanged is True and (moved is False or boot_screen is not None)
    return {"state": STALLED if stalled else SILENT, "evidence": evidence}


class EarlyScreens:
    """The first EARLY_FOR_S seconds of a start, seen every EARLY_EVERY_S seconds: the screen's hash, the
    text read from it and whether that text is a repair or recovery screen (REPAIR_SCREENS), appended to
    OUT/early-screens.jsonl. No picture is kept: each is deleted once hashed and read. The harness calls
    sample() from the loops it already runs (the wait for the agent, the pauses after it); nothing here
    runs in the background, because the control socket takes one command at a time."""

    def __init__(self, machine, every: float = EARLY_EVERY_S, until: float = EARLY_FOR_S):
        self.machine = machine
        self.every = every
        self.until = until
        self.samples: list[dict] = []
        self.next_at = 0.0
        self.path = machine.out / "early-screens.jsonl"

    def active(self) -> bool:
        return self.machine.seconds() < self.until

    def due(self) -> bool:
        return self.active() and time.time() >= self.next_at

    def seconds_to_next(self, default: float) -> float:
        """How long the caller may wait before the next sample is due (`default` once this window is over)."""
        if not self.active():
            return default
        return max(0.5, min(default, self.next_at - time.time()))

    def sample(self) -> dict:
        self.next_at = time.time() + self.every
        m = self.machine
        t = m.seconds()
        picture, text = m.screenshot("early", keep=True)
        timing = dict(getattr(m, "last_shot", None) or {})
        digest = screen_hash(picture)
        if picture is not None:
            picture.unlink(missing_ok=True)
        record = {"t": t, "screen": digest[:16] if digest else None, "text": " ".join(text.split())[:160],
                  "repair": repair_match(text), "grab_s": timing.get("grab_s"), "ocr_s": timing.get("ocr_s")}
        self.samples.append(record)
        try:
            with open(self.path, "a") as handle:
                handle.write(json.dumps(record) + "\n")
        except OSError:
            pass
        return record

    def summary(self) -> dict:
        """What results.json keeps: counts, the matches and what the samples cost."""
        ocr = [s["ocr_s"] for s in self.samples if isinstance(s.get("ocr_s"), (int, float))]
        grab = [s["grab_s"] for s in self.samples if isinstance(s.get("grab_s"), (int, float))]
        return {"samples": len(self.samples),
                "from_s": self.samples[0]["t"] if self.samples else None,
                "to_s": self.samples[-1]["t"] if self.samples else None,
                "distinct_screens": len({s["screen"] for s in self.samples if s.get("screen")}),
                "unreadable": sum(1 for s in self.samples if not s.get("screen")),
                "repair_screens": [{"t": s["t"], "name": s["repair"], "text": s["text"][:120]}
                                   for s in self.samples if s.get("repair")],
                "ocr_s_max": max(ocr) if ocr else None,
                "ocr_s_mean": round(sum(ocr) / len(ocr), 2) if ocr else None,
                "grab_s_max": max(grab) if grab else None,
                "file": self.path.name}


class Watch:
    """Samples one machine every `every` seconds into OUT/timeline.jsonl and asks decide()."""

    def __init__(self, machine, disks, work: pathlib.Path, params: dict | None = None,
                 every: float = 60, keep_every: int = 10, keep_last: int = 2):
        self.machine = machine
        self.disks = disks                    # a list of paths, or a callable returning one
        self.work = work
        self.params = params
        self.every = every
        self.keep_every = keep_every
        self.keep_last = keep_last
        self.timeline: list[dict] = []
        self.since = 0                        # decide() looks only at samples from here (after a reset)
        self.next_at = time.time() + every
        self.path = machine.out / "timeline.jsonl"
        self.recent: list[pathlib.Path] = []

    def due(self) -> bool:
        return time.time() >= self.next_at

    def sample(self) -> dict:
        self.next_at = time.time() + self.every
        m = self.machine
        picture, text = m.screenshot("watch", keep=True)
        record = {
            "t": m.seconds(), "utc": time.strftime("%H:%M:%S", time.gmtime()),
            "disk_bytes": allocated(self.disks() if callable(self.disks) else self.disks),
            "cpu_s": m.cpu_seconds(), "screen": screen_hash(picture), "text": text[:200],
        }
        try:
            record["free_bytes"] = shutil.disk_usage(self.work).free
        except OSError:
            record["free_bytes"] = None
        record["dead_end"] = classify(text)
        if self.timeline:
            previous = self.timeline[-1]
            span = max(1e-6, record["t"] - previous["t"])
            if record["cpu_s"] is not None and previous.get("cpu_s") is not None:
                record["cpu_share"] = round((record["cpu_s"] - previous["cpu_s"]) / span, 3)
            if record["disk_bytes"] is not None and previous.get("disk_bytes") is not None:
                record["disk_mib_per_min"] = round((record["disk_bytes"] - previous["disk_bytes"]) / MIB / span * 60, 1)
            record["screen_changed"] = record["screen"] != previous.get("screen")
        self.timeline.append(record)
        with open(self.path, "a") as handle:
            handle.write(json.dumps(record) + "\n")
        # Keep the last pictures and one in every `keep_every`; delete the rest (screens only, never disk content).
        if picture is not None:
            if len(self.timeline) % self.keep_every != 0:
                self.recent.append(picture)
            while len(self.recent) > self.keep_last:
                self.recent.pop(0).unlink(missing_ok=True)
        return record

    def verdict(self) -> dict | None:
        return decide(self.timeline[self.since:], self.params)

    def restart_window(self) -> None:
        """Forget the samples so far for the decision (after the machine was reset); they stay in the file."""
        self.since = len(self.timeline)
