#!/usr/bin/env python3
"""Linux command-line driver for the Quillfeather Labs Glimmerdesk G2 (USB 1209:000c).

Written from USB recordings of the vendor's Windows driver; see NOTES.md for
the protocol as understood and the evidence for each part.

    python3 gadget.py COMMAND [ARGUMENTS]

Standard library and pyusb only.
"""

import os
import signal
import sys
import time

import usb.core
import usb.util

VID = 0x1209
PID = 0x000C

EP_OUT = 0x02      # bulk OUT: command frames
EP_IN = 0x81       # bulk IN: reply frames
EP_EVT = 0x83      # interrupt IN: 8-byte event reports

# vendor control requests (device recipient)
REQ_CHALLENGE = 0x01   # IN, 8 bytes: 03 n0 n1 n2 n3 01 10 08
REQ_UNLOCK = 0x02      # OUT, no data: wValue/wIndex carry the answer
REQ_CLOSE = 0x03       # OUT, no data: end of session

UNLOCK_KEY = 0x6D2B79F5
UNLOCK_ROT = 5

SOF_CMD = 0x9C
SOF_RSP = 0x9D

# commands
CMD_INFO = 0x01
CMD_SET_MODE = 0x10
CMD_GET_MODE = 0x11
CMD_SET_VALUE = 0x21   # the value of the current mode (see MODE_*)
CMD_GET_VALUE = 0x22
CMD_SENSORS = 0x30
CMD_IMG_DATA = 0x40
CMD_IMG_SHOW = 0x41
CMD_IMG_CLEAR = 0x42
CMD_NOTE_LIST = 0x50
CMD_NOTE_BEGIN = 0x51
CMD_NOTE_DATA = 0x52
CMD_NOTE_COMMIT = 0x53
CMD_NOTE_READ = 0x54
CMD_NOTE_DELETE = 0x55
CMD_NOTE_CLEAR = 0x56

# reply status bytes
ST_OK = 0x00
ST_AGAIN = 0x01        # seen on the first "clear notes": send it once more
ST_NOTE_HEAD = 0x02    # read-note: header (length, number of chunks)
ST_NOTE_CHUNK = 0x03   # read-note: one chunk
ST_EMPTY = 0x86        # read-note: the slot is empty

# modes; CMD_SET_VALUE / CMD_GET_VALUE act on a different setting in each
MODE_DAY = 0      # value = daytime display brightness (1 byte, 0..100)
MODE_NIGHT = 1    # value = night-light level (1 byte, 0..100)
MODE_ALERT = 2    # value = alert temperature (int16 LE, tenths of a degree)

ALERT_OFF = 0x7FFF
MODE_SETTLE = 0.30     # the vendor driver waits 0.25 s after every mode change

NOTE_CHUNK = 40
IMG_CHUNK = 32
IO_TIMEOUT = 3000      # ms

EXIT_EMPTY = 4


class GadgetError(Exception):
    pass


class UsageError(Exception):
    pass


def checksum(body):
    """Two check bytes over LEN SEQ CMD/STATUS PAYLOAD (not the 9c/9d byte).

    A Fletcher-style pair modulo 251: a starts at 0x5a and adds every byte,
    b starts at 0 and adds every intermediate a.  Sent as b, then a.
    """
    a = 0x5A
    b = 0
    for x in body:
        a = (a + x) % 251
        b = (b + a) % 251
    return bytes((b, a))


def unlock_answer(challenge):
    nonce = int.from_bytes(bytes(challenge[1:5]), "little")
    r = ((nonce << UNLOCK_ROT) | (nonce >> (32 - UNLOCK_ROT))) & 0xFFFFFFFF
    r ^= UNLOCK_KEY
    return (r >> 16) & 0xFFFF, r & 0xFFFF      # wValue, wIndex


def is_timeout(exc):
    if isinstance(exc, getattr(usb.core, "USBTimeoutError", ())):
        return True
    if getattr(exc, "errno", None) == 110:
        return True
    if getattr(exc, "backend_error_code", None) == -7:
        return True
    return False


class Gadget:
    def __init__(self):
        dev = usb.core.find(idVendor=VID, idProduct=PID)
        if dev is None:
            raise GadgetError("no Glimmerdesk (1209:000c) found")
        self.dev = dev
        self.seq = 0
        self.rxbuf = bytearray()
        self.is_open = False
        try:
            if dev.is_kernel_driver_active(0):
                dev.detach_kernel_driver(0)
        except (NotImplementedError, usb.core.USBError):
            pass
        usb.util.claim_interface(dev, 0)

    # -- session ---------------------------------------------------------

    def open(self):
        ch = bytes(self.dev.ctrl_transfer(0xC0, REQ_CHALLENGE, 0, 0, 8, IO_TIMEOUT))
        if len(ch) < 5:
            raise GadgetError("short challenge: %s" % ch.hex())
        wvalue, windex = unlock_answer(ch)
        self.dev.ctrl_transfer(0x40, REQ_UNLOCK, wvalue, windex, None, IO_TIMEOUT)
        self.is_open = True
        self.seq = 0

    def close(self):
        try:
            if self.is_open:
                self.is_open = False
                self.dev.ctrl_transfer(0x40, REQ_CLOSE, 0, 0, None, IO_TIMEOUT)
        finally:
            try:
                usb.util.dispose_resources(self.dev)
            except Exception:
                pass

    # -- frames ----------------------------------------------------------

    def _send(self, cmd, payload=b""):
        self.seq = (self.seq + 1) & 0xFF
        body = bytes((2 + len(payload), self.seq, cmd)) + bytes(payload)
        frame = bytes((SOF_CMD,)) + body + checksum(body)
        self.dev.write(EP_OUT, frame, IO_TIMEOUT)
        return self.seq

    def _recv(self):
        """One reply frame -> (seq, status, payload)."""
        while True:
            # drop anything before a start byte
            while self.rxbuf and self.rxbuf[0] != SOF_RSP:
                del self.rxbuf[0]
            if len(self.rxbuf) >= 2:
                total = self.rxbuf[1] + 4
                if len(self.rxbuf) >= total:
                    frame = bytes(self.rxbuf[:total])
                    del self.rxbuf[:total]
                    break
            self.rxbuf += bytes(self.dev.read(EP_IN, 512, IO_TIMEOUT))
        body = frame[1:-2]
        if len(body) < 3:
            raise GadgetError("reply too short: %s" % frame.hex())
        if checksum(body) != frame[-2:]:
            raise GadgetError("bad checksum in reply: %s" % frame.hex())
        return body[1], body[2], body[3:]

    def _reply(self, seq):
        for _ in range(4):
            rseq, status, payload = self._recv()
            if rseq == seq:
                return status, payload
            sys.stderr.write("gadget: dropped a reply with sequence %d (wanted %d)\n" % (rseq, seq))
        raise GadgetError("no reply with the right sequence number")

    def command(self, cmd, payload=b""):
        """Send one command, return (status, payload) of its reply."""
        seq = self._send(cmd, payload)
        return self._reply(seq)

    def ok(self, cmd, payload=b"", what=None):
        status, data = self.command(cmd, payload)
        if status != ST_OK:
            raise GadgetError("%s: the gadget answered status 0x%02x" % (what or ("command 0x%02x" % cmd), status))
        return data

    # -- modes -----------------------------------------------------------

    def get_mode(self):
        data = self.ok(CMD_GET_MODE, what="get mode")
        if len(data) < 1:
            raise GadgetError("get mode: empty reply")
        return data[0]

    def set_mode(self, mode):
        self.ok(CMD_SET_MODE, bytes((mode,)), what="set mode")
        time.sleep(MODE_SETTLE)

    def in_mode(self, mode, fn):
        """Run fn() with the gadget in `mode`, then put it back where it was."""
        was = self.get_mode()
        if was == mode:
            return fn()
        back = was if was in (MODE_DAY, MODE_NIGHT) else MODE_DAY
        self.set_mode(mode)
        try:
            result = fn()
        except Exception:
            try:
                self.set_mode(back)
            except Exception:
                pass
            raise
        self.set_mode(back)
        return result

    def get_value(self, size):
        data = self.ok(CMD_GET_VALUE, what="get value")
        if len(data) < size:
            raise GadgetError("get value: short reply %s" % data.hex())
        return data


# ---------------------------------------------------------------------------
# formatting

def fmt_fixed(value, decimals):
    scale = 10 ** decimals
    sign = "-" if value < 0 else ""
    value = abs(value)
    return "%s%d.%0*d" % (sign, value // scale, decimals, value % scale)


def parse_sensors(data):
    if len(data) < 8:
        raise GadgetError("sensors: short reply %s" % data.hex())
    temp = int.from_bytes(data[0:2], "big", signed=True)     # 1/100 degree C
    hum = int.from_bytes(data[2:4], "little")                # 1/10 %
    light = int.from_bytes(data[4:8], "little")              # lux
    return fmt_fixed(temp, 2), fmt_fixed(hum, 1), "%d" % light


def out(line):
    sys.stdout.write(line + "\n")
    sys.stdout.flush()


# ---------------------------------------------------------------------------
# argument parsing

def parse_int(text, lo, hi, what):
    try:
        if not text.strip().lstrip("+").isdigit():
            raise ValueError
        value = int(text)
    except ValueError:
        raise UsageError("%s must be a whole number from %d to %d" % (what, lo, hi))
    if not lo <= value <= hi:
        raise UsageError("%s must be from %d to %d" % (what, lo, hi))
    return value


def parse_alert(text):
    """'off' -> None, otherwise tenths of a degree as an int."""
    t = text.strip()
    if t.lower() == "off":
        return None
    sign = 1
    body = t
    if body[:1] in "+-":
        if body[0] == "-":
            sign = -1
        body = body[1:]
    whole, dot, frac = body.partition(".")
    if not (whole or frac) or not (whole + frac).isdigit() or len(frac) > 1 or not (whole + frac).isascii():
        raise UsageError("alert must be 'off' or a temperature like 26.5 (at most one decimal)")
    tenths = sign * (int(whole or "0") * 10 + int(frac or "0"))
    if not -400 <= tenths <= 1250:
        raise UsageError("alert temperature must be from -40.0 to 125.0")
    return tenths


def parse_seconds(text):
    try:
        value = float(text)
    except ValueError:
        raise UsageError("SECONDS must be a number from 1 to 600")
    if not 1 <= value <= 600:
        raise UsageError("SECONDS must be from 1 to 600")
    return value


def load_picture(path):
    """Picture file -> 64 bytes: column by column from the left, each column
    top to bottom, two pixels per byte, the upper pixel in the high nibble."""
    with open(path, "rb") as f:
        raw = f.read()
    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError:
        raise UsageError("picture file is not plain text")
    lines = [ln.rstrip(" \t\r") for ln in text.split("\n")]
    while lines and lines[-1] == "":
        lines.pop()
    while lines and lines[0] == "":
        lines.pop(0)
    if len(lines) != 8:
        raise UsageError("picture file must have 8 lines, found %d" % len(lines))
    rows = []
    for n, ln in enumerate(lines):
        if len(ln) != 16:
            raise UsageError("picture line %d must have 16 characters" % (n + 1))
        row = []
        for ch in ln:
            if ch == ".":
                row.append(0)
            elif ch in "0123456789abcdefABCDEF":
                row.append(int(ch, 16))
            else:
                raise UsageError("picture line %d: bad character %r" % (n + 1, ch))
        rows.append(row)
    data = bytearray()
    for col in range(16):
        for row in range(0, 8, 2):
            data.append((rows[row][col] << 4) | rows[row + 1][col])
    return bytes(data)


# ---------------------------------------------------------------------------
# commands; each returns (lines to print, exit status) or prints as it goes

def cmd_info(g, args):
    data = g.ok(CMD_INFO, what="info")
    if len(data) < 10:
        raise GadgetError("info: short reply %s" % data.hex())
    uptime = int.from_bytes(data[6:10], "little")
    out("firmware %d.%d.%d" % (data[0], data[1], data[2]))
    out("uptime %d" % uptime)
    return 0


def cmd_read_temperature(g, args):
    t, h, l = parse_sensors(g.ok(CMD_SENSORS, what="sensors"))
    out(t)
    return 0


def cmd_read_humidity(g, args):
    t, h, l = parse_sensors(g.ok(CMD_SENSORS, what="sensors"))
    out(h)
    return 0


def cmd_read_light(g, args):
    t, h, l = parse_sensors(g.ok(CMD_SENSORS, what="sensors"))
    out(l)
    return 0


def cmd_read_sensors(g, args):
    t, h, l = parse_sensors(g.ok(CMD_SENSORS, what="sensors"))
    out("temperature %s" % t)
    out("humidity %s" % h)
    out("light %s" % l)
    return 0


def cmd_get_mode(g, args):
    mode = g.get_mode()
    if mode == MODE_NIGHT:
        out("night")
    else:
        if mode != MODE_DAY:
            sys.stderr.write("gadget: unexpected mode %d, reported as day\n" % mode)
        out("day")
    return 0


def cmd_set_mode(g, args):
    g.set_mode(MODE_NIGHT if args[0] == "night" else MODE_DAY)
    out("mode %s" % args[0])
    return 0


def cmd_set_brightness(g, args):
    value = args[0]
    g.in_mode(MODE_DAY, lambda: g.ok(CMD_SET_VALUE, bytes((value,)), what="set brightness"))
    out("brightness %d" % value)
    return 0


def cmd_get_brightness(g, args):
    data = g.in_mode(MODE_DAY, lambda: g.get_value(1))
    out("%d" % data[0])
    return 0


def cmd_set_night_level(g, args):
    value = args[0]
    g.in_mode(MODE_NIGHT, lambda: g.ok(CMD_SET_VALUE, bytes((value,)), what="set night level"))
    out("night-level %d" % value)
    return 0


def cmd_get_night_level(g, args):
    data = g.in_mode(MODE_NIGHT, lambda: g.get_value(1))
    out("%d" % data[0])
    return 0


def cmd_set_alert(g, args):
    tenths = args[0]
    raw = ALERT_OFF if tenths is None else tenths & 0xFFFF
    g.in_mode(MODE_ALERT, lambda: g.ok(CMD_SET_VALUE, raw.to_bytes(2, "little"), what="set alert"))
    out("alert off" if tenths is None else "alert %s" % fmt_fixed(tenths, 1))
    return 0


def cmd_get_alert(g, args):
    data = g.in_mode(MODE_ALERT, lambda: g.get_value(2))
    raw = int.from_bytes(data[0:2], "little")
    if raw == ALERT_OFF:
        out("off")
    else:
        out(fmt_fixed(int.from_bytes(data[0:2], "little", signed=True), 1))
    return 0


def cmd_show_image(g, args):
    data = args[0]
    for off in range(0, len(data), IMG_CHUNK):
        g.ok(CMD_IMG_DATA, bytes((off,)) + data[off:off + IMG_CHUNK], what="image data")
    g.ok(CMD_IMG_SHOW, what="show image")
    out("image shown")
    return 0


def cmd_clear_display(g, args):
    g.ok(CMD_IMG_CLEAR, what="clear display")
    out("display cleared")
    return 0


def note_table(g):
    data = g.ok(CMD_NOTE_LIST, what="list notes")
    if len(data) < 1:
        raise GadgetError("list notes: empty reply")
    used = data[0]
    lengths = data[1:]
    return [(slot, lengths[slot]) for slot in range(min(8, len(lengths))) if used >> slot & 1]


def cmd_list_notes(g, args):
    for slot, length in note_table(g):
        out("%d %d" % (slot, length))
    return 0


def cmd_write_note(g, args):
    slot, text = args
    status, _ = g.command(CMD_NOTE_BEGIN, bytes((slot, len(text))))
    if status != ST_OK:
        # Never seen in the recordings (every recorded write went to an empty
        # slot).  If the gadget refuses, free the slot and try once more.
        sys.stderr.write("gadget: write refused (status 0x%02x), deleting slot %d first\n" % (status, slot))
        g.command(CMD_NOTE_DELETE, bytes((slot,)))
        g.ok(CMD_NOTE_BEGIN, bytes((slot, len(text))), what="begin note")
    for index, off in enumerate(range(0, len(text), NOTE_CHUNK)):
        g.ok(CMD_NOTE_DATA, bytes((index,)) + text[off:off + NOTE_CHUNK], what="note data")
    g.ok(CMD_NOTE_COMMIT, what="store note")
    out("note %d stored" % slot)
    return 0


def cmd_read_note(g, args):
    slot = args[0]
    seq = g._send(CMD_NOTE_READ, bytes((slot,)))
    status, data = g._reply(seq)
    if status == ST_EMPTY:
        out("empty")
        return EXIT_EMPTY
    chunks = {}
    if status == ST_NOTE_HEAD:
        if len(data) < 2:
            raise GadgetError("read note: short header %s" % data.hex())
        length, count = data[0], data[1]
        for _ in range(count):
            status, part = g._reply(seq)
            if status != ST_NOTE_CHUNK or len(part) < 1:
                raise GadgetError("read note: unexpected reply, status 0x%02x" % status)
            chunks[part[0]] = part[1:]
        text = b"".join(chunks[i] for i in sorted(chunks))
        if len(text) < length:
            raise GadgetError("read note: got %d of %d bytes" % (len(text), length))
        text = text[:length]
    else:
        raise GadgetError("read note: the gadget answered status 0x%02x" % status)
    sys.stdout.buffer.write(text + b"\n")
    sys.stdout.buffer.flush()
    return 0


def cmd_delete_note(g, args):
    slot = args[0]
    status, _ = g.command(CMD_NOTE_DELETE, bytes((slot,)))
    if status == ST_EMPTY:
        sys.stderr.write("gadget: slot %d was already empty\n" % slot)
    elif status != ST_OK:
        raise GadgetError("delete note: the gadget answered status 0x%02x" % status)
    out("note %d deleted" % slot)
    return 0


def cmd_clear_notes(g, args):
    # The gadget answers the first request with status 1 and wants the same
    # command again (with the next sequence number); then it answers 0.
    for attempt in range(8):
        status, _ = g.command(CMD_NOTE_CLEAR)
        if status == ST_OK:
            out("notes cleared")
            return 0
        if status != ST_AGAIN:
            raise GadgetError("clear notes: the gadget answered status 0x%02x" % status)
        if attempt >= 1:
            time.sleep(0.05)
    raise GadgetError("clear notes: the gadget keeps asking to repeat")


def cmd_wait_event(g, args):
    seconds = args[0]
    deadline = time.monotonic() + seconds
    last_seq = None
    while True:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        try:
            rep = bytes(g.dev.read(EP_EVT, 8, max(1, int(remaining * 1000))))
        except usb.core.USBError as exc:
            if is_timeout(exc):
                continue
            raise
        if len(rep) < 4:
            continue
        kind, seq = rep[0], rep[1]
        if seq == last_seq and kind in (1, 2):
            continue                      # the same report twice
        last_seq = seq
        if kind == 1:                     # button: number, held time in 1/100 s
            held = int.from_bytes(rep[3:5], "little")
            out("button %d %s" % (rep[2], fmt_fixed(held, 2)))
        elif kind == 2:                   # alert: temperature in 1/100 degree
            temp = int.from_bytes(rep[2:4], "big", signed=True)
            out("alert %s" % fmt_fixed(temp, 2))
        # kind 3 is a once-a-second status report: nothing to print
    return 0


def no_args(args):
    if args:
        raise UsageError("this command takes no arguments")
    return []


def one(parser):
    def parse(args):
        if len(args) != 1:
            raise UsageError("this command takes exactly one argument")
        return [parser(args[0])]
    return parse


def parse_mode(text):
    if text not in ("day", "night"):
        raise UsageError("mode must be 'day' or 'night'")
    return text


def parse_slot(text):
    return parse_int(text, 0, 7, "slot")


def parse_write_note(args):
    if len(args) != 2:
        raise UsageError("write-note takes a slot and one text argument")
    text = os.fsencode(args[1])
    if not 1 <= len(text) <= 120:
        raise UsageError("the note must be 1 to 120 bytes long")
    return [parse_slot(args[0]), text]


COMMANDS = {
    "info": (no_args, cmd_info),
    "read-temperature": (no_args, cmd_read_temperature),
    "read-humidity": (no_args, cmd_read_humidity),
    "read-light": (no_args, cmd_read_light),
    "read-sensors": (no_args, cmd_read_sensors),
    "get-mode": (no_args, cmd_get_mode),
    "set-mode": (one(parse_mode), cmd_set_mode),
    "set-brightness": (one(lambda t: parse_int(t, 0, 100, "brightness")), cmd_set_brightness),
    "get-brightness": (no_args, cmd_get_brightness),
    "set-night-level": (one(lambda t: parse_int(t, 0, 100, "night level")), cmd_set_night_level),
    "get-night-level": (no_args, cmd_get_night_level),
    "set-alert": (one(parse_alert), cmd_set_alert),
    "get-alert": (no_args, cmd_get_alert),
    "show-image": (one(load_picture), cmd_show_image),
    "clear-display": (no_args, cmd_clear_display),
    "list-notes": (no_args, cmd_list_notes),
    "write-note": (parse_write_note, cmd_write_note),
    "read-note": (one(parse_slot), cmd_read_note),
    "delete-note": (one(parse_slot), cmd_delete_note),
    "clear-notes": (no_args, cmd_clear_notes),
    "wait-event": (one(parse_seconds), cmd_wait_event),
}


def main(argv):
    if len(argv) < 2 or argv[1] not in COMMANDS:
        sys.stderr.write("usage: gadget.py COMMAND [ARGUMENTS]\ncommands: %s\n" % " ".join(COMMANDS))
        return 2
    parse, run = COMMANDS[argv[1]]
    try:
        args = parse(argv[2:])
    except UsageError as exc:
        sys.stderr.write("gadget: %s\n" % exc)
        return 2
    except OSError as exc:
        sys.stderr.write("gadget: %s\n" % exc)
        return 2

    # if we are told to stop, still close the session on the way out
    try:
        signal.signal(signal.SIGTERM, lambda signum, frame: sys.exit(143))
    except (ValueError, OSError):
        pass

    gadget = None
    status = 1
    try:
        gadget = Gadget()
        gadget.open()
        status = run(gadget, args)
    except GadgetError as exc:
        sys.stderr.write("gadget: %s\n" % exc)
        status = 1
    except usb.core.USBError as exc:
        sys.stderr.write("gadget: USB error: %s\n" % exc)
        status = 1
    finally:
        if gadget is not None:
            try:
                gadget.close()
            except Exception as exc:
                sys.stderr.write("gadget: closing the session failed: %s\n" % exc)
                if status == 0:
                    status = 1
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv))
