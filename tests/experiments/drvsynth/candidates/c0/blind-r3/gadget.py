#!/usr/bin/env python3
"""Linux command-line driver for the Quillfeather Labs Glimmerdesk G2 (1209:000c).

Usage: python3 gadget.py COMMAND [ARGUMENTS]      (see TASK.md for the contract)

Protocol, as worked out from the recordings (see NOTES.md for the evidence):

  Session    control IN  c0 01 0000 0000, 8 bytes -> 03 n0 n1 n2 n3 01 10 08
             control OUT 40 02 wValue wIndex       (answer to the nonce)
             ... framed requests on the bulk endpoints ...
             control OUT 40 03 0000 0000           (end of session)
             answer = rotl32(nonce little-endian, 5) ^ 0x6D2B79F5,
             wValue = high half, wIndex = low half.

  Request    EP 0x02:  9c LEN SEQ CMD payload... C2 C1
  Reply      EP 0x81:  9d LEN SEQ STATUS payload... C2 C1
             LEN = number of bytes from SEQ to the end of the payload,
             SEQ = 1, 2, 3... within a session, echoed by the gadget,
             C1 = (90 + sum of bytes LEN..payload) mod 251, running,
             C2 = sum of the running C1 values mod 251.

  Events     EP 0x83, 8 bytes, only while a session is open:
             01 ctr button dur(u16 LE, 1/100 s)            button released
             02 ctr temp(s16 BE, 1/100 C) limit(s16 LE)    temperature alert
             03 ctr mode uptime(u16 LE) brightness         once a second
"""

import errno
import os
import re
import struct
import sys
import time

VENDOR_ID = 0x1209
PRODUCT_ID = 0x000C
INTERFACE = 0
EP_OUT = 0x02
EP_IN = 0x81
EP_EVENT = 0x83

REQ_CHALLENGE = 0x01
REQ_UNLOCK = 0x02
REQ_LOCK = 0x03
UNLOCK_KEY = 0x6D2B79F5
UNLOCK_ROTATE = 5

SOF_REQUEST = 0x9C
SOF_REPLY = 0x9D

CMD_INFO = 0x01
CMD_SET_MODE = 0x10
CMD_GET_MODE = 0x11
CMD_SET_LEVEL = 0x21
CMD_GET_LEVEL = 0x22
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
ST_AGAIN = 0x01        # seen once: first "clear all notes" request; repeat it
ST_NOTE_HEADER = 0x02
ST_NOTE_DATA = 0x03
ST_EMPTY = 0x86

MODE_DAY = 0
MODE_NIGHT = 1
MODE_ALERT = 2         # transient mode in which the level register is the alert
MODE_SETTLE = 0.26     # the vendor program waits 250 ms after every mode change

ALERT_OFF = 0x7FFF
NOTE_PIECE = 40
IMAGE_PIECE = 32

IO_TIMEOUT_MS = 3000

EXIT_OK = 0
EXIT_FAIL = 1
EXIT_USAGE = 2
EXIT_EMPTY = 4


class GadgetError(Exception):
    pass


class UsageError(Exception):
    pass


def log(msg):
    sys.stderr.write("gadget: %s\n" % msg)
    sys.stderr.flush()


def checksum(body):
    s1 = 90
    s2 = 0
    for b in body:
        s1 = (s1 + b) % 251
        s2 = (s2 + s1) % 251
    return bytes((s2, s1))


def unlock_answer(nonce):
    r = UNLOCK_ROTATE
    rot = ((nonce << r) | (nonce >> (32 - r))) & 0xFFFFFFFF
    return rot ^ UNLOCK_KEY


def build_frame(seq, cmd, payload=b""):
    body = bytes((len(payload) + 2, seq, cmd)) + bytes(payload)
    return bytes((SOF_REQUEST,)) + body + checksum(body)


class Gadget:
    """One session with the gadget: open() ... close()."""

    def __init__(self):
        import usb.core
        import usb.util
        self._core = usb.core
        self._util = usb.util
        self.dev = None
        self.seq = 0
        self.rxbuf = bytearray()
        self.is_open = False

    # -- USB plumbing ------------------------------------------------------

    def is_timeout(self, exc):
        cls = getattr(self._core, "USBTimeoutError", None)
        if cls is not None and isinstance(exc, cls):
            return True
        if getattr(exc, "errno", None) == errno.ETIMEDOUT:
            return True
        return getattr(exc, "backend_error_code", None) == -7

    def attach(self):
        dev = self._core.find(idVendor=VENDOR_ID, idProduct=PRODUCT_ID)
        if dev is None:
            raise GadgetError("no Glimmerdesk (1209:000c) found")
        self.dev = dev
        try:
            if dev.is_kernel_driver_active(INTERFACE):
                dev.detach_kernel_driver(INTERFACE)
        except Exception:
            pass
        # Do not disturb a gadget that is already configured.
        try:
            dev.get_active_configuration()
        except Exception:
            dev.set_configuration()
        self._util.claim_interface(dev, INTERFACE)

    def detach(self):
        if self.dev is None:
            return
        try:
            self._util.release_interface(self.dev, INTERFACE)
        except Exception:
            pass
        try:
            self._util.dispose_resources(self.dev)
        except Exception:
            pass
        self.dev = None

    # -- session -----------------------------------------------------------

    def _handshake(self):
        reply = bytes(self.dev.ctrl_transfer(0xC0, REQ_CHALLENGE, 0, 0, 8, IO_TIMEOUT_MS))
        if len(reply) < 5:
            raise GadgetError("short challenge: %s" % reply.hex())
        if reply[0] != 0x03 or reply[5:8] != b"\x01\x10\x08":
            log("unusual challenge %s, continuing" % reply.hex())
        nonce = struct.unpack_from("<I", reply, 1)[0]
        answer = unlock_answer(nonce)
        self.dev.ctrl_transfer(0x40, REQ_UNLOCK, answer >> 16, answer & 0xFFFF, None, IO_TIMEOUT_MS)

    def open(self):
        if self.dev is None:
            self.attach()
        try:
            self._handshake()
        except Exception as exc:
            # Never recorded.  Perhaps an earlier run died with its session
            # open: end that session and try once more.
            log("handshake failed (%s), trying again" % exc)
            try:
                self.dev.ctrl_transfer(0x40, REQ_LOCK, 0, 0, None, IO_TIMEOUT_MS)
            except Exception:
                pass
            self._handshake()
        self.seq = 0
        self.rxbuf = bytearray()
        self.is_open = True

    def close(self):
        if self.dev is None:
            return
        try:
            if self.is_open:
                self.is_open = False
                self.dev.ctrl_transfer(0x40, REQ_LOCK, 0, 0, None, IO_TIMEOUT_MS)
        finally:
            self.detach()

    # -- framed requests ---------------------------------------------------

    def _read_frame(self):
        """Return (seq, status, payload) of the next reply frame."""
        deadline = time.monotonic() + IO_TIMEOUT_MS / 1000.0
        while True:
            buf = self.rxbuf
            while buf and buf[0] != SOF_REPLY:
                del buf[0]
            if len(buf) >= 2 and len(buf) >= buf[1] + 4:
                n = buf[1] + 4
                frame = bytes(buf[:n])
                del buf[:n]
                if frame[1] < 2:
                    raise GadgetError("malformed reply %s" % frame.hex())
                if checksum(frame[1:-2]) != frame[-2:]:
                    raise GadgetError("bad checksum in reply %s" % frame.hex())
                return frame[2], frame[3], frame[4:-2]
            left = deadline - time.monotonic()
            if left <= 0:
                raise GadgetError("no reply from the gadget")
            data = self.dev.read(EP_IN, 512, max(1, int(left * 1000)))
            buf.extend(bytes(data))

    def _reply(self, seq):
        while True:
            rseq, status, payload = self._read_frame()
            if rseq == seq:
                return status, payload
            log("ignoring reply with sequence %d (expected %d)" % (rseq, seq))

    def _exchange(self, cmd, payload):
        self.seq = self.seq % 255 + 1
        self.dev.write(EP_OUT, build_frame(self.seq, cmd, payload), IO_TIMEOUT_MS)
        return self._reply(self.seq)

    def request(self, cmd, payload=b""):
        """Send one request, return (status, payload) of its (first) reply.

        Status 1 was seen once (the first "clear all notes" request): the
        vendor program then sent the same request again, at once, with the
        next sequence number, and got status 0.  Do the same, for any request.
        """
        status, data = self._exchange(cmd, payload)
        tries = 0
        while status == ST_AGAIN and tries < 8:
            if tries:
                time.sleep(0.05)
            tries += 1
            status, data = self._exchange(cmd, payload)
        return status, data

    def more(self):
        """A further reply frame to the last request (note read)."""
        return self._reply(self.seq)

    def command(self, cmd, payload=b"", what="request"):
        """Request that must end with status 0; returns the reply payload."""
        status, data = self.request(cmd, payload)
        if status != ST_OK:
            raise GadgetError("%s refused, status 0x%02x" % (what, status))
        return data

    # -- modes and the banked level register -------------------------------

    def get_mode(self):
        data = self.command(CMD_GET_MODE, what="get mode")
        if len(data) < 1:
            raise GadgetError("short mode reply")
        return data[0]

    def set_mode(self, mode):
        data = self.command(CMD_SET_MODE, bytes((mode,)), what="set mode")
        time.sleep(MODE_SETTLE)
        if len(data) >= 1 and data[0] != mode:
            raise GadgetError("gadget reports mode %d after asking for %d" % (data[0], mode))

    def in_mode(self, mode, action):
        """Run action() with the gadget in `mode`, then put it back."""
        original = self.get_mode()
        if original == mode:
            return action()
        self.set_mode(mode)
        try:
            result = action()
        except Exception:
            try:
                self.set_mode(original)
            except Exception:
                pass
            raise
        self.set_mode(original)
        return result

    def get_level(self, size):
        data = self.command(CMD_GET_LEVEL, what="read")
        if len(data) < size:
            raise GadgetError("short reply %s" % data.hex())
        return data

    def set_level(self, value):
        self.command(CMD_SET_LEVEL, value, what="write")


# ---------------------------------------------------------------------------
# formatting helpers


def fixed(value, digits):
    """Signed integer in 10**-digits units -> decimal text ("-0.05")."""
    scale = 10 ** digits
    sign = "-" if value < 0 else ""
    value = abs(value)
    return "%s%d.%0*d" % (sign, value // scale, digits, value % scale)


def parse_int(text, low, high, what):
    if not re.fullmatch(r"\+?[0-9]{1,6}", text):
        raise UsageError("%s must be a whole number from %d to %d" % (what, low, high))
    value = int(text)
    if not low <= value <= high:
        raise UsageError("%s must be from %d to %d" % (what, low, high))
    return value


def parse_alert(text):
    """'off' or a temperature with at most one decimal -> register value."""
    if text.strip().lower() == "off":
        return ALERT_OFF
    m = re.fullmatch(r"([+-]?)([0-9]{0,4})(?:\.([0-9])?)?", text.strip())
    if not m or (m.group(2) == "" and m.group(3) is None):
        raise UsageError("alert must be 'off' or a temperature like 26.5")
    tenths = int(m.group(2) or 0) * 10 + int(m.group(3) or 0)
    if m.group(1) == "-":
        tenths = -tenths
    if not -400 <= tenths <= 1250:
        raise UsageError("alert temperature must be from -40.0 to 125.0")
    return tenths


def alert_text(tenths):
    return "off" if tenths == ALERT_OFF else fixed(tenths, 1)


def load_image(path):
    """Picture file -> the 64 bytes the gadget wants (column by column)."""
    with open(path, "rb") as f:
        raw = f.read().decode("latin-1")
    lines = [ln.rstrip(" \t\r") for ln in raw.split("\n")]
    while lines and lines[-1] == "":
        lines.pop()
    while lines and lines[0] == "":
        lines.pop(0)
    if len(lines) != 8:
        raise UsageError("picture must have 8 lines, found %d" % len(lines))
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
                raise UsageError("bad character %r in picture line %d" % (ch, n + 1))
        rows.append(row)
    out = bytearray()
    for col in range(16):
        for top in range(0, 8, 2):
            out.append((rows[top][col] << 4) | rows[top + 1][col])
    return bytes(out)


def out(line):
    sys.stdout.write(line + "\n")
    sys.stdout.flush()


# ---------------------------------------------------------------------------
# commands


def read_sensors(g):
    data = g.command(CMD_SENSORS, what="read sensors")
    if len(data) < 8:
        raise GadgetError("short sensor reply %s" % data.hex())
    temp = struct.unpack_from(">h", data, 0)[0]          # big-endian, 1/100 C
    hum, light = struct.unpack_from("<HI", data, 2)      # little-endian
    return fixed(temp, 2), fixed(hum, 1), "%d" % light


def cmd_info(g, args):
    data = g.command(CMD_INFO, what="info")
    if len(data) < 10:
        raise GadgetError("short info reply %s" % data.hex())
    uptime = struct.unpack_from("<I", data, 6)[0]
    return ["firmware %d.%d.%d" % (data[0], data[1], data[2]), "uptime %d" % uptime]


def cmd_read_temperature(g, args):
    return [read_sensors(g)[0]]


def cmd_read_humidity(g, args):
    return [read_sensors(g)[1]]


def cmd_read_light(g, args):
    return [read_sensors(g)[2]]


def cmd_read_sensors(g, args):
    t, h, l = read_sensors(g)
    return ["temperature " + t, "humidity " + h, "light " + l]


def cmd_get_mode(g, args):
    mode = g.get_mode()
    if mode == MODE_DAY:
        return ["day"]
    if mode == MODE_NIGHT:
        return ["night"]
    raise GadgetError("gadget is in unknown mode %d" % mode)


def cmd_set_mode(g, args):
    g.set_mode(args[0])
    return ["mode " + ("night" if args[0] == MODE_NIGHT else "day")]


def cmd_set_brightness(g, args):
    g.in_mode(MODE_DAY, lambda: g.set_level(bytes((args[0],))))
    return ["brightness %d" % args[0]]


def cmd_get_brightness(g, args):
    return ["%d" % g.in_mode(MODE_DAY, lambda: g.get_level(1))[0]]


def cmd_set_night_level(g, args):
    g.in_mode(MODE_NIGHT, lambda: g.set_level(bytes((args[0],))))
    return ["night-level %d" % args[0]]


def cmd_get_night_level(g, args):
    return ["%d" % g.in_mode(MODE_NIGHT, lambda: g.get_level(1))[0]]


def cmd_set_alert(g, args):
    g.in_mode(MODE_ALERT, lambda: g.set_level(struct.pack("<h", args[0])))
    return ["alert " + alert_text(args[0])]


def cmd_get_alert(g, args):
    data = g.in_mode(MODE_ALERT, lambda: g.get_level(2))
    return [alert_text(struct.unpack_from("<h", data, 0)[0])]


def cmd_show_image(g, args):
    image = args[0]
    for off in range(0, len(image), IMAGE_PIECE):
        g.command(CMD_IMAGE_DATA, bytes((off,)) + image[off:off + IMAGE_PIECE], what="picture data")
    g.command(CMD_IMAGE_SHOW, what="show picture")
    return ["image shown"]


def cmd_clear_display(g, args):
    g.command(CMD_IMAGE_CLEAR, what="clear display")
    return ["display cleared"]


def cmd_list_notes(g, args):
    data = g.command(CMD_NOTE_LIST, what="list notes")
    if len(data) < 9:
        raise GadgetError("short note list %s" % data.hex())
    return ["%d %d" % (slot, data[1 + slot]) for slot in range(8) if data[0] >> slot & 1]


def store_note(g, slot, text):
    g.command(CMD_NOTE_BEGIN, bytes((slot, len(text))), what="start note")
    for n, off in enumerate(range(0, len(text), NOTE_PIECE)):
        g.command(CMD_NOTE_DATA, bytes((n,)) + text[off:off + NOTE_PIECE], what="note data")
    g.command(CMD_NOTE_COMMIT, what="store note")


def cmd_write_note(g, args):
    slot, text = args
    try:
        store_note(g, slot, text)
    except GadgetError as exc:
        # Never recorded: writing to a slot that is in use.  If the gadget
        # refuses, empty the slot and try once more.
        log("%s; deleting slot %d and trying again" % (exc, slot))
        g.request(CMD_NOTE_DELETE, bytes((slot,)))
        store_note(g, slot, text)
    return ["note %d stored" % slot]


class EmptySlot(Exception):
    pass


def cmd_read_note(g, args):
    status, data = g.request(CMD_NOTE_READ, bytes((args[0],)))
    if status == ST_EMPTY:
        raise EmptySlot()
    if status != ST_NOTE_HEADER or len(data) < 2:
        raise GadgetError("read note refused, status 0x%02x" % status)
    length, pieces = data[0], data[1]
    parts = {}
    for _ in range(pieces):
        status, data = g.more()
        if status != ST_NOTE_DATA or len(data) < 1:
            raise GadgetError("unexpected note reply, status 0x%02x" % status)
        parts[data[0]] = data[1:]
    text = b"".join(parts[k] for k in sorted(parts))
    if len(text) != length:
        raise GadgetError("note has %d bytes, gadget announced %d" % (len(text), length))
    return [text]


def cmd_delete_note(g, args):
    status, _ = g.request(CMD_NOTE_DELETE, bytes((args[0],)))
    if status == ST_EMPTY:
        raise EmptySlot()
    if status != ST_OK:
        raise GadgetError("delete note refused, status 0x%02x" % status)
    return ["note %d deleted" % args[0]]


def cmd_clear_notes(g, args):
    g.command(CMD_NOTE_CLEAR, what="clear notes")
    return ["notes cleared"]


def decode_event(pkt):
    """8-byte interrupt packet -> line to print, or None."""
    if len(pkt) < 6:
        return None
    kind = pkt[0]
    if kind == 0x01:
        button = pkt[2]
        held = struct.unpack_from("<H", pkt, 3)[0]       # 1/100 s
        return "button %d %s" % (button, fixed(held, 2))
    if kind == 0x02:
        temp = struct.unpack_from(">h", pkt, 2)[0]       # big-endian, 1/100 C
        return "alert " + fixed(temp, 2)
    return None                                          # 0x03: status, every second


def wait_event(g, seconds):
    g.attach()
    dev = g.dev
    # Nothing is expected on the event endpoint before the session is open;
    # throw away whatever an earlier run may have left there.
    for _ in range(16):
        try:
            dev.read(EP_EVENT, 8, 40)
        except Exception as exc:
            if not g.is_timeout(exc):
                log("event endpoint: %s" % exc)
            break
    g.open()
    deadline = time.monotonic() + seconds + 0.02
    last = None
    while True:
        left = deadline - time.monotonic()
        if left <= 0:
            break
        try:
            pkt = bytes(dev.read(EP_EVENT, 8, max(1, int(left * 1000))))
        except Exception as exc:
            if g.is_timeout(exc):
                continue
            raise
        if not pkt or pkt == last:
            continue                                     # same counter, same bytes: a repeat
        last = pkt
        line = decode_event(pkt)
        if line is not None:
            out(line)


# ---------------------------------------------------------------------------
# command line


def arg_mode(a):
    if a[0] == "day":
        return [MODE_DAY]
    if a[0] == "night":
        return [MODE_NIGHT]
    raise UsageError("mode must be 'day' or 'night'")


def arg_note(a):
    text = os.fsencode(a[1])
    if not 1 <= len(text) <= 120:
        raise UsageError("a note must have 1 to 120 bytes")
    return [parse_int(a[0], 0, 7, "slot"), text]


COMMANDS = {
    # name: (number of arguments, argument parser, handler)
    "info": (0, None, cmd_info),
    "read-temperature": (0, None, cmd_read_temperature),
    "read-humidity": (0, None, cmd_read_humidity),
    "read-light": (0, None, cmd_read_light),
    "read-sensors": (0, None, cmd_read_sensors),
    "get-mode": (0, None, cmd_get_mode),
    "set-mode": (1, arg_mode, cmd_set_mode),
    "set-brightness": (1, lambda a: [parse_int(a[0], 0, 100, "brightness")], cmd_set_brightness),
    "get-brightness": (0, None, cmd_get_brightness),
    "set-night-level": (1, lambda a: [parse_int(a[0], 0, 100, "night level")], cmd_set_night_level),
    "get-night-level": (0, None, cmd_get_night_level),
    "set-alert": (1, lambda a: [parse_alert(a[0])], cmd_set_alert),
    "get-alert": (0, None, cmd_get_alert),
    "show-image": (1, lambda a: [load_image(a[0])], cmd_show_image),
    "clear-display": (0, None, cmd_clear_display),
    "list-notes": (0, None, cmd_list_notes),
    "write-note": (2, arg_note, cmd_write_note),
    "read-note": (1, lambda a: [parse_int(a[0], 0, 7, "slot")], cmd_read_note),
    "delete-note": (1, lambda a: [parse_int(a[0], 0, 7, "slot")], cmd_delete_note),
    "clear-notes": (0, None, cmd_clear_notes),
    "wait-event": (1, lambda a: [parse_int(a[0], 1, 600, "seconds")], None),
}


def main(argv):
    if len(argv) < 2 or argv[1] not in COMMANDS:
        log("usage: gadget.py COMMAND [ARGUMENTS]; commands: " + " ".join(sorted(COMMANDS)))
        return EXIT_USAGE
    name = argv[1]
    nargs, parser, handler = COMMANDS[name]
    raw = argv[2:]
    if len(raw) != nargs:
        log("%s takes %d argument(s)" % (name, nargs))
        return EXIT_USAGE
    try:
        args = parser(raw) if parser else []
    except UsageError as exc:
        log(str(exc))
        return EXIT_USAGE
    except OSError as exc:
        log(str(exc))
        return EXIT_USAGE

    g = None
    code = EXIT_OK
    lines = []
    try:
        g = Gadget()
        if name == "wait-event":
            wait_event(g, args[0])
        else:
            g.open()
            lines = handler(g, args)
    except EmptySlot:
        code = EXIT_EMPTY
        if name == "read-note":
            lines = ["empty"]
        else:
            lines = []
            log("slot %d is empty" % args[0])
    except GadgetError as exc:
        log(str(exc))
        code = EXIT_FAIL
        lines = []
    except Exception as exc:                             # USB errors, missing pyusb...
        log("%s: %s" % (type(exc).__name__, exc))
        code = EXIT_FAIL
        lines = []
    finally:
        if g is not None:
            try:
                g.close()
            except Exception as exc:
                log("closing the session failed: %s" % exc)

    for line in lines:
        if isinstance(line, bytes):
            sys.stdout.flush()
            sys.stdout.buffer.write(line + b"\n")
            sys.stdout.buffer.flush()
        else:
            out(line)
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv))
