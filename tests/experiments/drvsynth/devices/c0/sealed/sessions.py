#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""SEALED: the capture sessions of device c0 (the stage B desk gadget),
run by bench/sessions.py. Moved here unchanged from bench/sessions.py
when the bench learnt to handle several devices.

A device's session script defines SESSIONS (title, list of steps.Step),
PROGRAM and DRIVER_INF (file names in the Windows build's output),
DRIVER_LOG_STEPS (lines the driver host's log must contain) and, when a
step shows a picture, as_matrix (the picture as the device reports it).
"""

from __future__ import annotations

from steps import Step

PROGRAM = "gadget.exe"
DRIVER_INF = "qfdesk.inf"
DRIVER_LOG_STEPS = ("qfdesk: DriverEntry", "qfdesk: EvtDevicePrepareHardware", "qfdesk: EvtDeviceD0Entry",
                    "WdfUsbTargetPipeConfigContinuousReader returned 0x00000000")

# ---------------------------------------------------------------- pictures

def grid(rows: list[str]) -> list[str]:
    assert len(rows) == 8 and all(len(r) == 16 for r in rows), rows
    return rows


SMILEY = grid([
    "....ffffffff....",
    "..ff........ff..",
    ".f..ff....ff..f.",
    "f...ff....ff...f",
    "f..............f",
    "f..8........8..f",
    ".f..88888888..f.",
    "..ff........ff..",
])
DIAGONAL = grid(["".join("f" if c // 2 == r else "." for c in range(16)) for r in range(8)])
GRADIENT = grid(["".join("0123456789abcdef"[c] if c else "." for c in range(16)) for _ in range(8)])
CORNER = grid(["f" + "." * 15] + ["." * 16] * 7)
STEPS = grid(["".join("0123456789abcdef"[2 * r + (c % 2)] if 2 * r + (c % 2) else "." for c in range(16))
              for r in range(8)])
LETTERS = grid([
    "fff.f..f.fff....",
    ".f..f..f.f..f...",
    ".f..f..f.fff....",
    ".f..f..f.f.f....",
    ".f...ff..f..f...",
    "................",
    "5555555555555555",
    "................",
])
LONG_NOTE = ("The quick brown fox jumps over the lazy dog. Pack my box with five dozen liquor jugs! "
             "0123456789")


def as_matrix(rows: list[str]) -> list[str]:
    """The picture as the device reports it (0 for off)."""
    return [r.replace(".", "0") for r in rows]


def sensors(t: float, h: float, lux: int) -> list[str]:
    return [f"temperature {t:.2f}", f"humidity {h:.1f}", f"light {lux}"]


# ---------------------------------------------------------------- sessions

def info_check(firmware: str):
    def check(lines, state):
        ok = (len(lines) == 2 and lines[0] == f"firmware {firmware}" and lines[1].startswith("uptime ")
              and abs(int(lines[1].split()[1]) - state["uptime"]) <= 3)
        return ok, f"{lines} vs uptime {state['uptime']}"
    return check


SESSIONS = [
    ("First use", [
        Step("asked for the device information", ["info"], check=info_check("3.1.4")),
        Step("read all sensors", ["read-sensors"], sensors(21.37, 45.2, 312),
             world={"temperature": 21.37, "humidity": 45.2, "light": 312}),
        Step("asked which mode the gadget is in", ["get-mode"], ["day"]),
        Step("asked for the display brightness", ["get-brightness"], ["60"]),
        Step("asked for the night-light level", ["get-night-level"], ["10"]),
        Step("asked for the temperature alert", ["get-alert"], ["off"]),
        Step("listed the stored notes (there were none)", ["list-notes"], []),
    ]),
    ("Brightness", [
        Step("set the display brightness to 40", ["set-brightness", "40"], ["brightness 40"],
             state={"day_brightness": 40, "mode": "day"}),
        Step("asked for the display brightness", ["get-brightness"], ["40"]),
        Step("set the display brightness to 41", ["set-brightness", "41"], ["brightness 41"],
             state={"day_brightness": 41}),
        Step("set the display brightness to 75", ["set-brightness", "75"], ["brightness 75"],
             state={"day_brightness": 75}),
        Step("set the display brightness to 0", ["set-brightness", "0"], ["brightness 0"],
             state={"day_brightness": 0}),
        Step("set the display brightness to 100", ["set-brightness", "100"], ["brightness 100"],
             state={"day_brightness": 100}),
        Step("set the display brightness to 7", ["set-brightness", "7"], ["brightness 7"],
             state={"day_brightness": 7}),
        Step("asked for the display brightness", ["get-brightness"], ["7"]),
    ]),
    ("Night mode", [
        Step("switched to night mode", ["set-mode", "night"], ["mode night"], state={"mode": "night"}),
        Step("asked which mode the gadget is in", ["get-mode"], ["night"]),
        Step("set the night-light level to 10", ["set-night-level", "10"], ["night-level 10"],
             state={"night_level": 10, "mode": "night"}),
        Step("asked for the night-light level", ["get-night-level"], ["10"]),
        Step("set the night-light level to 3", ["set-night-level", "3"], ["night-level 3"],
             state={"night_level": 3, "mode": "night"}),
        Step("set the (daytime) display brightness to 55 while in night mode", ["set-brightness", "55"],
             ["brightness 55"], state={"day_brightness": 55, "night_level": 3, "mode": "night"}),
        Step("asked for the display brightness", ["get-brightness"], ["55"], state={"mode": "night"}),
        Step("asked for the night-light level", ["get-night-level"], ["3"]),
        Step("switched back to day mode", ["set-mode", "day"], ["mode day"], state={"mode": "day"}),
        Step("asked which mode the gadget is in", ["get-mode"], ["day"]),
    ]),
    ("Sensors through the day", [
        Step("read all sensors (early morning, lights off)", ["read-sensors"], sensors(18.05, 38.1, 0),
             world={"temperature": 18.05, "humidity": 38.1, "light": 0}),
        Step("read the temperature (office, afternoon)", ["read-temperature"], ["23.90"],
             world={"temperature": 23.90, "humidity": 52.7, "light": 815}),
        Step("read the humidity", ["read-humidity"], ["52.7"]),
        Step("read the light level", ["read-light"], ["815"]),
        Step("read all sensors (gadget out on the balcony in winter)", ["read-sensors"], sensors(-1.25, 81.0, 15),
             world={"temperature": -1.25, "humidity": 81.0, "light": 15}),
        Step("read all sensors (gadget in direct sunlight)", ["read-sensors"], sensors(30.42, 29.9, 70210),
             world={"temperature": 30.42, "humidity": 29.9, "light": 70210}),
        Step("read all sensors (by the window, cloudy)", ["read-sensors"], sensors(12.0, 60.0, 65535),
             world={"temperature": 12.00, "humidity": 60.0, "light": 65535}),
        Step("read all sensors (bathroom after a shower, under a lamp)", ["read-sensors"],
             sensors(0.07, 99.9, 131072), world={"temperature": 0.07, "humidity": 99.9, "light": 131072}),
        Step("read the temperature (gadget in the freezer)", ["read-temperature"], ["-12.34"],
             world={"temperature": -12.34, "humidity": 5.5, "light": 1}),
        Step("read the light level", ["read-light"], ["1"]),
    ]),
    ("Notes", [
        Step("listed the stored notes (none)", ["list-notes"], []),
        Step("stored the note 'hello' in slot 0", ["write-note", "0", "hello"], ["note 0 stored"],
             state={"notes": {"0": "hello"}}),
        Step("stored the note 'Buy milk and eggs' in slot 3", ["write-note", "3", "Buy milk and eggs"],
             ["note 3 stored"], state={"notes": {"0": "hello", "3": "Buy milk and eggs"}}),
        Step("listed the stored notes", ["list-notes"], ["0 5", "3 17"]),
        Step("read the note in slot 0", ["read-note", "0"], ["hello"]),
        Step("read the note in slot 3", ["read-note", "3"], ["Buy milk and eggs"]),
        Step(f"stored a long note in slot 7: '{LONG_NOTE}'", ["write-note", "7", LONG_NOTE], ["note 7 stored"]),
        Step("read the note in slot 7", ["read-note", "7"], [LONG_NOTE]),
        Step("tried to read slot 5, which is empty", ["read-note", "5"], ["empty"], exit=4),
        Step("deleted the note in slot 3", ["delete-note", "3"], ["note 3 deleted"],
             state={"notes": {"0": "hello", "7": LONG_NOTE}}),
        Step("listed the stored notes", ["list-notes"], ["0 5", f"7 {len(LONG_NOTE)}"]),
    ]),
    ("Pictures", [
        Step("showed a smiley on the display", ["show-image"], ["image shown"], image=SMILEY),
        Step("showed a diagonal line", ["show-image"], ["image shown"], image=DIAGONAL),
        Step("showed a left-to-right brightness ramp", ["show-image"], ["image shown"], image=GRADIENT),
        Step("lit only the top-left pixel, fully", ["show-image"], ["image shown"], image=CORNER),
        Step("showed a pattern of brightness steps", ["show-image"], ["image shown"], image=STEPS),
        Step("cleared the display", ["clear-display"], ["display cleared"],
             state={"picture": ["0" * 16] * 8}),
    ]),
    ("Alert and buttons", [
        Step("set the temperature alert to 26.5 degrees", ["set-alert", "26.5"], ["alert 26.5"],
             world={"temperature": 24.00}, state={"alert": 26.5, "mode": "day"}),
        Step("asked for the temperature alert", ["get-alert"], ["26.5"]),
        Step("watched the gadget for 10 seconds", ["wait-event", "10"], ["button 1 0.30", "alert 27.12",
                                                                          "button 2 1.62"],
             events=[(1.5, {"press": (1, 0.30)}, "briefly pressed button 1 (about 0.3 s)"),
                     (3.0, {"temperature": 25.80}, "the room warmed up a little"),
                     (4.5, {"temperature": 27.12}, "the room warmed up past the alert temperature"),
                     (6.0, {"press": (2, 1.62)}, "held button 2 down (about 1.6 s)")]),
        Step("switched the temperature alert off", ["set-alert", "off"], ["alert off"], state={"alert": None}),
        Step("asked for the temperature alert", ["get-alert"], ["off"]),
    ]),
    ("Clearing the notes", [
        Step("stored the note 'temp' in slot 1", ["write-note", "1", "temp"], ["note 1 stored"]),
        Step("stored the note 'call Ana at 5' in slot 2", ["write-note", "2", "call Ana at 5"], ["note 2 stored"]),
        Step("listed the stored notes", ["list-notes"], ["0 5", "1 4", "2 13", f"7 {len(LONG_NOTE)}"]),
        Step("cleared all notes", ["clear-notes"], ["notes cleared"], state={"notes": {}}),
        Step("listed the stored notes (none left)", ["list-notes"], []),
    ]),
    ("Evening", [
        Step("asked for the device information", ["info"], check=info_check("3.1.4")),
        Step("switched to night mode", ["set-mode", "night"], ["mode night"], state={"mode": "night"}),
        Step("set the (daytime) display brightness to 20", ["set-brightness", "20"], ["brightness 20"],
             state={"day_brightness": 20, "mode": "night"}),
        Step("set the night-light level to 1", ["set-night-level", "1"], ["night-level 1"],
             state={"night_level": 1, "mode": "night"}),
        Step("read all sensors", ["read-sensors"], sensors(19.5, 48.0, 2),
             world={"temperature": 19.50, "humidity": 48.0, "light": 2}),
        Step("watched the gadget for 6 seconds", ["wait-event", "6"], ["button 1 0.84", "button 1 0.12"],
             events=[(1.5, {"press": (1, 0.84)}, "pressed button 1 (about 0.8 s)"),
                     (3.0, {"press": (1, 0.12)}, "tapped button 1 very briefly")]),
        Step("asked which mode the gadget is in", ["get-mode"], ["night"]),
        Step("switched back to day mode", ["set-mode", "day"], ["mode day"], state={"mode": "day"}),
    ]),
    ("Frost alert and a last picture", [
        Step("set the temperature alert to -5.0 degrees", ["set-alert", "-5.0"], ["alert -5.0"],
             world={"temperature": -7.00}, state={"alert": -5.0}),
        Step("asked for the temperature alert", ["get-alert"], ["-5.0"]),
        Step("watched the gadget for 6 seconds", ["wait-event", "6"], ["alert -3.25"],
             events=[(2.0, {"temperature": -3.25}, "the gadget (outdoors) warmed up past the alert temperature")]),
        Step("set the temperature alert to 30 degrees", ["set-alert", "30"], ["alert 30.0"], state={"alert": 30.0}),
        Step("asked for the temperature alert", ["get-alert"], ["30.0"]),
        Step("switched the temperature alert off", ["set-alert", "off"], ["alert off"], state={"alert": None}),
        Step("showed the letters 'TUR' with a line under them", ["show-image"], ["image shown"], image=LETTERS),
        Step("asked for the display brightness", ["get-brightness"], ["20"]),
    ]),
]
