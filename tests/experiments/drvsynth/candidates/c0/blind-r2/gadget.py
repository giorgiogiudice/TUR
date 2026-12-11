#!/usr/bin/env python3
"""Linux command-line driver for the Quillfeather Labs Glimmerdesk G2
(USB 1209:000c), written from USB recordings of the vendor's Windows driver.

    python3 gadget.py COMMAND [ARGUMENTS]

Needs Python 3 and pyusb.  See NOTES.md beside this file for the protocol
and for what is known and what is guessed.

Protocol in short
-----------------
Session (control transfers, vendor, device recipient):
    IN  c0 01 0 0, 8 bytes : 03 n0 n1 n2 n3 01 10 08   (nonce n0..n3)
    OUT 40 02 wValue wIndex: unlock; (wValue << 16 | wIndex) =
                             rotl32(nonce little endian, 5) ^ 0x6D2B79F5
    OUT 40 03 0 0          : end of session
Commands (bulk OUT 0x02) and answers (bulk IN 0x81):
    9c LEN SEQ CMD    payload... C2 C1
    9d LEN SEQ STATUS payload... C2 C1
    LEN = 2 + len(payload); SEQ = 1, 2, ... per session;
    C1/C2 = Fletcher sums modulo 251 over LEN..payload, C1 starting at 0x5a.
Events (interrupt IN 0x83, 8 bytes) arrive while a session is open.
"""

import errno
import os
import re
import sys
import time

VID = 0x1209
PID = 0x000C
INTERFACE = 0
EP_OUT = 0x02
EP_IN = 0x81
EP_EVT = 0x83

REQ_CHALLENGE = 0x01
REQ_UNLOCK = 0x02
REQ_CLOSE = 0x03
UNLOCK_KEY = 0x6D2B79F5
UNLOCK_ROT = 5

HDR_OUT = 0x9C
HDR_IN = 0x9D

CMD_INFO = 0x01
CMD_SET_MODE = 0x10
CMD_GET_MODE = 0x11
CMD_SET_VALUE = 0x21
CMD_GET_VALUE = 0x22
CMD_SENSORS = 0x30
CMD_IMAGE_DATA = 0x40
CMD_IMAGE_SHOW = 0x41
CMD_IMAGE_CLEAR = 0x42
CMD_NOTE_LIST = 0x50
CMD_NOTE_BEGIN = 0x51
CMD_NOTE_DATA = 0x52
CMD_NOTE_COMMIT = 0x53
CMD_NOTE_READ = 0x54
CMD_NOTE_DELETE = 0x55
CMD_NOTE_CLEAR = 0x56

ST_OK = 0x00
ST_AGAIN = 0x01       # seen as the first answer to "clear all notes"
ST_HEADER = 0x02      # first frame of a multi-frame answer
ST_PART = 0x03        # following frames of a multi-frame answer
ST_EMPTY = 0x86       # note slot is empty

MODE_DAY = 0
MODE_NIGHT = 1
MODE_ALERT = 2        # the "value" (0x21/0x22) is the alert temperature
ALERT_OFF = 0x7FFF

MODE_SETTLE = 0.26    # the vendor program waits 250 ms after every mode switch
NOTE_CHUNK = 40
NOTE_MAX = 120
NOTE_SLOTS = 8

EVT_BUTTON = 0x01
EVT_ALERT = 0x02
EVT_STATUS = 0x03     # once a second; not shown to the user

CTRL_TIMEOUT_MS = 2000
BULK_TIMEOUT_MS = 3000

EXIT_OK = 0
EXIT_FAIL = 1
EXIT_USAGE = 2
EXIT_EMPTY = 4


class GadgetError(Exception):
    """The gadget did something this driver does not accept."""


class UsageError(Exception):
    """The command line is wrong."""


# --------------------------------------------------------------------------
# small helpers
# --------------------------------------------------------------------------

def checksum(body):
    """Check bytes for LEN..payload: Fletcher style, modulo 251."""
    s1, s2 = 0x5A, 0
    for b in body:
        s1 = (s1 + b) % 251
        s2 = (s2 + s1) % 251
    return bytes((s2, s1))


def build_frame(seq, cmd, payload=b""):
    payload = bytes(payload)
    if len(payload) > 253:
        raise GadgetError("payload too long")
    body = bytes((len(payload) + 2, seq & 0xFF, cmd)) + payload
    return bytes((HDR_OUT,)) + body + checksum(body)


def unlock_code(challenge):
    """(wValue, wIndex) answering the 8 challenge bytes."""
    challenge = bytes(challenge)
    if len(challenge) < 5:
        raise GadgetError("short challenge: %s" % challenge.hex())
    n = int.from_bytes(challenge[1:5], "little")
    r = ((n << UNLOCK_ROT) | (n >> (32 - UNLOCK_ROT))) & 0xFFFFFFFF
    r ^= UNLOCK_KEY
    return (r >> 16) & 0xFFFF, r & 0xFFFF


def s16(v):
    return v - 0x10000 if v & 0x8000 else v


def fixed(value, decimals):
    """An integer in 1/10**decimals units as a decimal number (-5, 2 -> -0.05)."""
    scale = 10 ** decimals
    sign = "-" if value < 0 else ""
    value = abs(value)
    return "%s%d.%0*d" % (sign, value // scale, decimals, value % scale)


# --------------------------------------------------------------------------
# USB transport (pyusb)
# --------------------------------------------------------------------------

class UsbTransport:
    def __init__(self):
        try:
            import usb.core
            import usb.util
        except ImportError as e:
            raise GadgetError("pyusb is not installed: %s" % e)
        self._core = usb.core
        self._util = usb.util
        try:
            dev = usb.core.find(idVendor=VID, idProduct=PID)
        except Exception as e:  # no backend, ...
            raise GadgetError("cannot search the USB bus: %s" % e)
        if dev is None:
            raise GadgetError("no Glimmerdesk G2 (1209:000c) found")
        self.dev = dev
        try:
            if dev.is_kernel_driver_active(INTERFACE):
                dev.detach_kernel_driver(INTERFACE)
        except Exception:
            pass
        # The gadget is normally configured already; do not send another
        # SET_CONFIGURATION unless it is really unconfigured.
        try:
            dev.get_active_configuration()
        except Exception:
            try:
                dev.set_configuration()
            except Exception as e:
                raise GadgetError("cannot configure the gadget: %s" % e)
        try:
            usb.util.claim_interface(dev, INTERFACE)
        except Exception as e:
            raise GadgetError("cannot claim the gadget's interface: %s" % e)

    def _is_timeout(self, e):
        t = getattr(self._core, "USBTimeoutError", None)
        if t is not None and isinstance(e, t):
            return True
        if getattr(e, "errno", None) == errno.ETIMEDOUT:
            return True
        if getattr(e, "backend_error_code", None) == -7:   # LIBUSB_ERROR_TIMEOUT
            return True
        return "timed out" in str(e).lower() or "timeout" in str(e).lower()

    def ctrl_in(self, request, value, index, length):
        try:
            return bytes(self.dev.ctrl_transfer(0xC0, request, value, index,
                                                length, CTRL_TIMEOUT_MS))
        except self._core.USBError as e:
            raise GadgetError("control read %02x failed: %s" % (request, e))

    def ctrl_out(self, request, value, index):
        try:
            self.dev.ctrl_transfer(0x40, request, value, index, None,
                                   CTRL_TIMEOUT_MS)
        except self._core.USBError as e:
            raise GadgetError("control write %02x failed: %s" % (request, e))

    def bulk_out(self, data):
        try:
            n = self.dev.write(EP_OUT, bytes(data), BULK_TIMEOUT_MS)
        except self._core.USBError as e:
            raise GadgetError("bulk write failed: %s" % e)
        if n != len(data):
            raise GadgetError("short bulk write (%d of %d)" % (n, len(data)))

    def bulk_in(self, timeout_ms=BULK_TIMEOUT_MS):
        """One bulk-IN transfer; None on timeout."""
        try:
            return bytes(self.dev.read(EP_IN, 512, max(1, int(timeout_ms))))
        except self._core.USBError as e:
            if self._is_timeout(e):
                return None
            raise GadgetError("bulk read failed: %s" % e)

    def event_in(self, timeout_ms):
        """One interrupt-IN packet; None on timeout."""
        try:
            return bytes(self.dev.read(EP_EVT, 8, max(1, int(timeout_ms))))
        except self._core.USBError as e:
            if self._is_timeout(e):
                return None
            raise GadgetError("event read failed: %s" % e)

    def close(self):
        try:
            self._util.release_interface(self.dev, INTERFACE)
        except Exception:
            pass
        try:
            self._util.dispose_resources(self.dev)
        except Exception:
            pass


# --------------------------------------------------------------------------
# the gadget
# --------------------------------------------------------------------------

class Gadget:
    def __init__(self, transport, sleep=time.sleep, clock=time.monotonic):
        self.tr = transport
        self.sleep = sleep
        self.clock = clock
        self.seq = 0
        self.rx = b""
        self.is_open = False

    # ---- session ---------------------------------------------------------

    def open(self):
        challenge = self.tr.ctrl_in(REQ_CHALLENGE, 0, 0, 8)
        value, index = unlock_code(challenge)
        self.tr.ctrl_out(REQ_UNLOCK, value, index)
        self.seq = 0
        self.rx = b""
        self.is_open = True

    def close(self):
        if self.is_open:
            self.is_open = False
            self.tr.ctrl_out(REQ_CLOSE, 0, 0)

    # ---- frames ----------------------------------------------------------

    def _send(self, cmd, payload=b""):
        self.seq = (self.seq + 1) & 0xFF
        self.tr.bulk_out(build_frame(self.seq, cmd, payload))
        return self.seq

    def _recv(self, seq):
        """The next answer frame with this seq: (status, payload)."""
        deadline = self.clock() + BULK_TIMEOUT_MS / 1000.0
        skipped = 0
        while True:
            frame = self._take_frame()
            if frame is None:
                left = deadline - self.clock()
                if left <= 0:
                    raise GadgetError("no answer from the gadget")
                data = self.tr.bulk_in(left * 1000.0)
                if data is None:
                    raise GadgetError("no answer from the gadget")
                self.rx += data
                continue
            if frame[2] != seq:
                # an answer to something older: drop it
                skipped += 1
                if skipped > 8:
                    raise GadgetError("answers do not match the command")
                continue
            return frame[3], frame[4:-2]

    def _take_frame(self):
        """Cut one complete, checked frame off the receive buffer."""
        buf = self.rx
        if len(buf) < 2:
            if buf and buf[0] != HDR_IN:
                self.rx = b""
                raise GadgetError("bad answer: %s" % buf.hex())
            return None
        if buf[0] != HDR_IN or buf[1] < 2:
            self.rx = b""
            raise GadgetError("bad answer: %s" % buf.hex())
        total = buf[1] + 4
        if len(buf) < total:
            return None
        frame, self.rx = buf[:total], buf[total:]
        if checksum(frame[1:-2]) != frame[-2:]:
            self.rx = b""
            raise GadgetError("bad checksum in answer: %s" % frame.hex())
        return frame

    def command(self, cmd, payload=b""):
        """Send a command, return (status, payload) of its answer.

        Status 01 ("again", seen for clear-notes) is answered the way the
        vendor program does: by sending the same command once more.
        """
        tries = 0
        while True:
            seq = self._send(cmd, payload)
            status, data = self._recv(seq)
            if status != ST_AGAIN:
                return status, data
            tries += 1
            if tries >= 8:
                raise GadgetError("command %02x: the gadget keeps answering "
                                  "'again'" % cmd)
            if tries > 1:
                self.sleep(0.05)

    def simple(self, cmd, payload=b"", minlen=0):
        """A command that must answer status 0; returns the payload."""
        status, data = self.command(cmd, payload)
        if status != ST_OK:
            raise GadgetError("command %02x refused, status %02x" % (cmd, status))
        if len(data) < minlen:
            raise GadgetError("command %02x: short answer %s" % (cmd, data.hex()))
        return data

    # ---- features --------------------------------------------------------

    def info(self):
        d = self.simple(CMD_INFO, minlen=10)
        return (d[0], d[1], d[2]), int.from_bytes(d[6:10], "little")

    def sensors(self):
        """(temperature in 1/100 C, humidity in 1/10 %, light in lux)."""
        d = self.simple(CMD_SENSORS, minlen=8)
        return (s16(int.from_bytes(d[0:2], "big")),
                int.from_bytes(d[2:4], "little"),
                int.from_bytes(d[4:8], "little"))

    def get_mode(self):
        return self.simple(CMD_GET_MODE, minlen=1)[0]

    def set_mode(self, mode):
        d = self.simple(CMD_SET_MODE, bytes((mode,)))
        self.sleep(MODE_SETTLE)
        if d and d[0] != mode:
            raise GadgetError("the gadget went to mode %d, not %d" % (d[0], mode))

    def _in_mode(self, mode, action):
        """Run action() with the gadget in `mode`, then put it back."""
        current = self.get_mode()
        if current == mode and current in (MODE_DAY, MODE_NIGHT):
            return action()
        # Day and night are the only modes a gadget should be found in; if it
        # was left in the alert mode (a run that was killed?), end in day mode.
        back = current if current in (MODE_DAY, MODE_NIGHT) else MODE_DAY
        if current == mode:
            result = action()
            self.set_mode(back)
            return result
        try:
            self.set_mode(mode)
            result = action()
        except Exception:
            try:
                self.set_mode(back)
            except Exception:
                pass
            raise
        self.set_mode(back)
        return result

    def _get_value(self, size):
        d = self.simple(CMD_GET_VALUE, minlen=size)
        return int.from_bytes(d[:size], "little")

    def _set_value(self, value, size):
        self.simple(CMD_SET_VALUE, (value & (256 ** size - 1)).to_bytes(size, "little"))

    def get_level(self, mode):
        return self._in_mode(mode, lambda: self._get_value(1))

    def set_level(self, mode, level):
        self._in_mode(mode, lambda: self._set_value(level, 1))

    def get_alert(self):
        """Alert temperature in 1/10 C, or None when the alert is off."""
        raw = self._in_mode(MODE_ALERT, lambda: self._get_value(2))
        return None if raw == ALERT_OFF else s16(raw)

    def set_alert(self, tenths):
        raw = ALERT_OFF if tenths is None else tenths & 0xFFFF
        self._in_mode(MODE_ALERT, lambda: self._set_value(raw, 2))

    def show_image(self, pixels):
        """pixels: 8 rows of 16 levels (0..15), top row first."""
        data = bytearray()
        for col in range(16):
            for row in range(0, 8, 2):
                data.append((pixels[row][col] << 4) | pixels[row + 1][col])
        for off in range(0, len(data), 32):
            self.simple(CMD_IMAGE_DATA, bytes((off,)) + bytes(data[off:off + 32]))
        self.simple(CMD_IMAGE_SHOW)

    def clear_display(self):
        self.simple(CMD_IMAGE_CLEAR)

    def list_notes(self):
        """[(slot, length), ...] of the stored notes."""
        d = self.simple(CMD_NOTE_LIST, minlen=1 + NOTE_SLOTS)
        return [(slot, d[1 + slot]) for slot in range(NOTE_SLOTS)
                if d[0] & (1 << slot)]

    def _write_note_once(self, slot, text):
        status, _ = self.command(CMD_NOTE_BEGIN, bytes((slot, len(text))))
        if status != ST_OK:
            return status
        for idx, off in enumerate(range(0, len(text), NOTE_CHUNK)):
            status, _ = self.command(CMD_NOTE_DATA,
                                     bytes((idx,)) + text[off:off + NOTE_CHUNK])
            if status != ST_OK:
                return status
        status, _ = self.command(CMD_NOTE_COMMIT)
        return status

    def write_note(self, slot, text):
        status = self._write_note_once(slot, text)
        if status != ST_OK:
            # Not seen in the recordings (they only write to empty slots):
            # if the gadget refuses, free the slot and try once more.
            self.command(CMD_NOTE_DELETE, bytes((slot,)))
            status = self._write_note_once(slot, text)
        if status != ST_OK:
            raise GadgetError("the gadget refused the note, status %02x" % status)

    def read_note(self, slot):
        """The note's bytes, or None for an empty slot."""
        tries = 0
        while True:
            seq = self._send(CMD_NOTE_READ, bytes((slot,)))
            status, d = self._recv(seq)
            if status != ST_AGAIN:
                break
            tries += 1
            if tries >= 8:
                raise GadgetError("read note: the gadget keeps answering 'again'")
            self.sleep(0.05)
        if status == ST_EMPTY:
            return None
        if status != ST_HEADER or len(d) < 2:
            raise GadgetError("read note refused, status %02x %s" % (status, d.hex()))
        length, nparts = d[0], d[1]
        parts = {}
        for _ in range(nparts):
            status, d = self._recv(seq)
            if status != ST_PART or len(d) < 1:
                raise GadgetError("read note: bad part, status %02x" % status)
            parts[d[0]] = d[1:]
        text = b"".join(parts[i] for i in sorted(parts))
        if len(parts) != nparts or len(text) != length:
            raise GadgetError("read note: got %d bytes in %d parts, expected "
                              "%d in %d" % (len(text), len(parts), length, nparts))
        if length == 0:
            return None
        return text

    def delete_note(self, slot):
        status, _ = self.command(CMD_NOTE_DELETE, bytes((slot,)))
        if status not in (ST_OK, ST_EMPTY):   # an empty slot is deleted enough
            raise GadgetError("delete refused, status %02x" % status)

    def clear_notes(self):
        self.simple(CMD_NOTE_CLEAR)

    # ---- events ----------------------------------------------------------

    def drain_events(self):
        """Throw away event packets left over from before (the vendor driver
        reads the event endpoint all the time, so it never has leftovers)."""
        try:
            for _ in range(32):
                if self.tr.event_in(50) is None:
                    return
        except GadgetError:
            pass

    def watch(self, seconds, emit):
        """Report button and alert events for `seconds` (session is open)."""
        end = self.clock() + seconds
        errors = 0
        while True:
            left = end - self.clock()
            if left <= 0:
                return
            try:
                pkt = self.tr.event_in(left * 1000.0)
            except GadgetError:
                errors += 1
                if errors >= 5:
                    raise
                self.sleep(0.01)
                continue
            errors = 0
            if not pkt:
                continue
            line = decode_event(pkt)
            if line is not None:
                emit(line)


def decode_event(pkt):
    """The line to print for an event packet, or None."""
    pkt = bytes(pkt)
    if len(pkt) >= 5 and pkt[0] == EVT_BUTTON:
        held = pkt[3] | (pkt[4] << 8)                 # 1/100 s
        return "button %d %s" % (pkt[2], fixed(held, 2))
    if len(pkt) >= 4 and pkt[0] == EVT_ALERT:
        return "alert %s" % fixed(s16((pkt[2] << 8) | pkt[3]), 2)
    return None


# --------------------------------------------------------------------------
# command line
# --------------------------------------------------------------------------

def parse_int(text, low, high, what):
    if not re.fullmatch(r"[0-9]{1,6}", text or ""):
        raise UsageError("%s must be a number from %d to %d" % (what, low, high))
    value = int(text)
    if not low <= value <= high:
        raise UsageError("%s must be from %d to %d" % (what, low, high))
    return value


def parse_alert(text):
    """'off' -> None, otherwise the temperature in tenths of a degree."""
    if text.strip().lower() == "off":
        return None
    m = re.fullmatch(r"([+-]?)([0-9]{1,4})(?:\.([0-9]?))?", text.strip())
    if not m:
        raise UsageError("alert must be 'off' or a temperature like 26.5")
    tenths = int(m.group(2)) * 10 + int(m.group(3) or "0")
    if m.group(1) == "-":
        tenths = -tenths
    if not -400 <= tenths <= 1250:
        raise UsageError("alert temperature must be from -40.0 to 125.0")
    return tenths


def parse_mode(text):
    modes = {"day": MODE_DAY, "night": MODE_NIGHT}
    if text not in modes:
        raise UsageError("mode must be 'day' or 'night'")
    return modes[text]


def load_picture(path):
    try:
        with open(path, "rb") as f:
            raw = f.read()
    except OSError as e:
        raise UsageError("cannot read picture file: %s" % e)
    lines = raw.decode("latin-1").replace("\r\n", "\n").replace("\r", "\n").split("\n")
    lines = [ln.rstrip(" \t") for ln in lines]
    while lines and lines[-1] == "":
        lines.pop()
    if len(lines) != 8:
        raise UsageError("picture must have 8 lines, has %d" % len(lines))
    pixels = []
    for ln in lines:
        if len(ln) != 16:
            raise UsageError("picture lines must have 16 characters")
        row = []
        for ch in ln:
            if ch == ".":
                row.append(0)
            elif ch in "0123456789abcdefABCDEF":
                row.append(int(ch, 16))
            else:
                raise UsageError("bad character %r in picture" % ch)
        pixels.append(row)
    return pixels


def note_bytes(text):
    data = os.fsencode(text)
    if not 1 <= len(data) <= NOTE_MAX:
        raise UsageError("a note must be 1 to %d bytes" % NOTE_MAX)
    return data


# Each command: (number of arguments, prepare(args) -> plan).  The plan is
# checked before the gadget is touched.  run(gadget, plan) -> (lines, status).

def _lines(*lines):
    return [ln.encode("ascii") for ln in lines], EXIT_OK


def cmd_info(g, a):
    (major, minor, patch), uptime = g.info()
    return _lines("firmware %d.%d.%d" % (major, minor, patch), "uptime %d" % uptime)


def cmd_read_temperature(g, a):
    return _lines(fixed(g.sensors()[0], 2))


def cmd_read_humidity(g, a):
    return _lines(fixed(g.sensors()[1], 1))


def cmd_read_light(g, a):
    return _lines("%d" % g.sensors()[2])


def cmd_read_sensors(g, a):
    t, h, l = g.sensors()
    return _lines("temperature %s" % fixed(t, 2), "humidity %s" % fixed(h, 1),
                  "light %d" % l)


def cmd_get_mode(g, a):
    mode = g.get_mode()
    if mode == MODE_DAY:
        return _lines("day")
    if mode == MODE_NIGHT:
        return _lines("night")
    raise GadgetError("the gadget is in unknown mode %d" % mode)


def cmd_set_mode(g, a):
    g.set_mode(a)
    return _lines("mode %s" % ("night" if a == MODE_NIGHT else "day"))


def cmd_set_brightness(g, a):
    g.set_level(MODE_DAY, a)
    return _lines("brightness %d" % a)


def cmd_get_brightness(g, a):
    return _lines("%d" % g.get_level(MODE_DAY))


def cmd_set_night_level(g, a):
    g.set_level(MODE_NIGHT, a)
    return _lines("night-level %d" % a)


def cmd_get_night_level(g, a):
    return _lines("%d" % g.get_level(MODE_NIGHT))


def cmd_set_alert(g, a):
    g.set_alert(a)
    return _lines("alert %s" % ("off" if a is None else fixed(a, 1)))


def cmd_get_alert(g, a):
    v = g.get_alert()
    return _lines("off" if v is None else fixed(v, 1))


def cmd_show_image(g, a):
    g.show_image(a)
    return _lines("image shown")


def cmd_clear_display(g, a):
    g.clear_display()
    return _lines("display cleared")


def cmd_list_notes(g, a):
    return _lines(*["%d %d" % sl for sl in g.list_notes()])


def cmd_write_note(g, a):
    slot, text = a
    g.write_note(slot, text)
    return _lines("note %d stored" % slot)


def cmd_read_note(g, a):
    text = g.read_note(a)
    if text is None:
        return [b"empty"], EXIT_EMPTY
    return [text], EXIT_OK


def cmd_delete_note(g, a):
    g.delete_note(a)
    return _lines("note %d deleted" % a)


def cmd_clear_notes(g, a):
    g.clear_notes()
    return _lines("notes cleared")


def _slot(args):
    return parse_int(args[0], 0, NOTE_SLOTS - 1, "slot")


COMMANDS = {
    "info": (0, lambda a: None, cmd_info),
    "read-temperature": (0, lambda a: None, cmd_read_temperature),
    "read-humidity": (0, lambda a: None, cmd_read_humidity),
    "read-light": (0, lambda a: None, cmd_read_light),
    "read-sensors": (0, lambda a: None, cmd_read_sensors),
    "get-mode": (0, lambda a: None, cmd_get_mode),
    "set-mode": (1, lambda a: parse_mode(a[0]), cmd_set_mode),
    "set-brightness": (1, lambda a: parse_int(a[0], 0, 100, "brightness"), cmd_set_brightness),
    "get-brightness": (0, lambda a: None, cmd_get_brightness),
    "set-night-level": (1, lambda a: parse_int(a[0], 0, 100, "night level"), cmd_set_night_level),
    "get-night-level": (0, lambda a: None, cmd_get_night_level),
    "set-alert": (1, lambda a: parse_alert(a[0]), cmd_set_alert),
    "get-alert": (0, lambda a: None, cmd_get_alert),
    "show-image": (1, lambda a: load_picture(a[0]), cmd_show_image),
    "clear-display": (0, lambda a: None, cmd_clear_display),
    "list-notes": (0, lambda a: None, cmd_list_notes),
    "write-note": (2, lambda a: (_slot(a), note_bytes(a[1])), cmd_write_note),
    "read-note": (1, _slot, cmd_read_note),
    "delete-note": (1, _slot, cmd_delete_note),
    "clear-notes": (0, lambda a: None, cmd_clear_notes),
}


def _write_lines(out, lines):
    for ln in lines:
        out.write(ln + b"\n")
    out.flush()


def run_wait_event(seconds, transport_factory, out, sleep, clock):
    tr = transport_factory()
    try:
        g = Gadget(tr, sleep=sleep, clock=clock)
        g.drain_events()
        g.open()
        try:
            g.watch(seconds, lambda line: _write_lines(out, [line.encode("ascii")]))
        finally:
            try:
                g.close()
            except GadgetError as e:
                sys.stderr.write("gadget.py: warning: %s\n" % e)
    finally:
        tr.close()
    return EXIT_OK


def run_command(run, plan, transport_factory, out, sleep, clock):
    tr = transport_factory()
    try:
        g = Gadget(tr, sleep=sleep, clock=clock)
        g.open()
        try:
            lines, status = run(g, plan)
        except Exception:
            try:
                g.close()
            except Exception:
                pass
            raise
        try:
            g.close()
        except GadgetError as e:
            sys.stderr.write("gadget.py: warning: %s\n" % e)
    finally:
        tr.close()
    _write_lines(out, lines)
    return status


def main(argv=None, transport_factory=UsbTransport, out=None,
         sleep=time.sleep, clock=time.monotonic):
    argv = sys.argv[1:] if argv is None else list(argv)
    out = sys.stdout.buffer if out is None else out
    try:
        if not argv:
            raise UsageError("usage: gadget.py COMMAND [ARGUMENTS]; commands: "
                             + ", ".join(sorted(list(COMMANDS) + ["wait-event"])))
        name, args = argv[0], argv[1:]
        if name == "wait-event":
            if len(args) != 1:
                raise UsageError("wait-event takes SECONDS")
            seconds = parse_int(args[0], 1, 600, "SECONDS")
            return run_wait_event(seconds, transport_factory, out, sleep, clock)
        if name not in COMMANDS:
            raise UsageError("unknown command %r" % name)
        nargs, prepare, run = COMMANDS[name]
        if len(args) != nargs:
            raise UsageError("%s takes %d argument(s)" % (name, nargs))
        plan = prepare(args)
        return run_command(run, plan, transport_factory, out, sleep, clock)
    except UsageError as e:
        sys.stderr.write("gadget.py: %s\n" % e)
        return EXIT_USAGE
    except GadgetError as e:
        sys.stderr.write("gadget.py: %s\n" % e)
        return EXIT_FAIL
    except KeyboardInterrupt:
        return 130
    except Exception as e:  # anything unexpected: fail, never print to stdout
        sys.stderr.write("gadget.py: error: %r\n" % (e,))
        return EXIT_FAIL


def _on_sigterm(signum, frame):
    raise KeyboardInterrupt()


if __name__ == "__main__":
    try:
        import signal
        signal.signal(signal.SIGTERM, _on_sigterm)   # end the session on the way out
    except Exception:
        pass
    code = main()
    try:
        sys.stdout.flush()
    except Exception:
        pass
    sys.exit(code)
