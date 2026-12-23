#!/usr/bin/env python3
"""Linux command-line driver for the Larchmont Test Systems Cartwell CW-2 dock.

    python3 cartwell.py COMMAND [ARGUMENTS]

Written from USB recordings only (see NOTES.md for the evidence).  Needs
Python 3 and pyusb over libusb-1.0, nothing else.

The protocol, as recorded
-------------------------
Every job is one or more *commands*.  A command is

  1. a 32-byte header on the bulk OUT endpoint (0x09):

        0..3    length of the data stage, big-endian (0 if none)
        4..19   arguments, zero padded
        20..23  tag, big-endian: random for the first command of a program,
                then +1 for every further command
        24      number of argument bytes used
        25..26  zero
        27      opcode
        28..31  bc 74 c0 cf

  2. an optional data stage: OUT on 0x09 or IN on 0x86, in transfers of at
     most 16384 bytes,
  3. the status, read with the vendor control request c1 85 (16 bytes):
     [0] opcode, [1..2] refusal code (0 = fine), [11] busy, [12..15] tag.
     It is polled every 50 ms while busy,
  4. a closing handshake in the direction opposite to the data: a
     zero-length packet read from 0x86 (commands with no data or OUT data),
     or a zero-length packet written to 0x09 (commands with IN data).

A refused command stalls its data stage or its handshake.  The program then
reads the status (it holds the reason), clears the halt on both endpoints
and sends the vendor request 41 13, which leaves the dock ready again.
"""

import errno
import hashlib
import os
import struct
import sys
import time

VID, PID = 0x1209, 0x000F
INTERFACE = 0
EP_OUT_DEFAULT, EP_IN_DEFAULT = 0x09, 0x86

MAGIC = bytes.fromhex("bc74c0cf")

OP_READ = 0xE0      # args: address (LE32), length (BE32); data IN
OP_WRITE = 0x2E     # args: address (LE32), length (BE32); data OUT
OP_ERASE = 0x4F     # args: address (LE32), length (BE32); no data, busy for long
OP_LOCK = 0x2B      # args: one byte, ea = keep the instrument off, 00 = let it back
OP_ARM = 0x67       # no args; sent once before an erase
OP_RESTART = 0x3E   # args: 12 bytes, the last four = 400 big-endian

LOCK_ON, LOCK_OFF = 0xEA, 0x00
RESTART_ARGS = bytes(8) + struct.pack(">I", 400)

# Addresses: top byte selects the memory, the low 24 bits are the offset.
BASE_STORAGE = 0xDF000000
BASE_SCRATCH = 0x3A000000
INFO_ADDRESS = 0x9A001860
INFO_LENGTH = 16
REGION_SPAN = 0x01000000

PAGE = 256          # storage is read from and written in whole 256-byte pages
BLOCK = 4096        # and erased in 4096-byte blocks
CHUNK = 16384       # largest single bulk transfer the vendor driver used

ERR_BOUNDARY = 0x7EF0
ERR_OUTSIDE = 0x52D7
ERR_INSTRUMENT = 0xE5B5
ERR_RESTARTING = 0xC91F

REFUSALS = {
    ERR_BOUNDARY: "refused: not on a block boundary",
    ERR_OUTSIDE: "refused: outside the cartridge",
    ERR_INSTRUMENT: "refused: the instrument was writing at the same time",
    ERR_RESTARTING: "refused: the cartridge is restarting",
}

EXIT_OK, EXIT_FAIL, EXIT_USAGE, EXIT_REFUSED, EXIT_DIFFERS = 0, 1, 2, 5, 7

POLL_INTERVAL = 0.05            # the vendor program polls the status every 50 ms
# The vendor program stays silent for 1.0 s after the restart command and for
# 2.0 s after a "restarting" refusal, and the next program's first transfer
# came 0.73 s after that.  Keep the same distance to the next transfer.
RESTART_WAIT = 1.75
RESTARTING_REFUSAL_WAIT = 2.75
READY_PATIENCE_REFUSAL = 30.0   # how much longer to wait for the dock after a refusal
TIME_BUDGET = 112.0             # every command must finish within 120 s

CTRL_TIMEOUT = 5000             # milliseconds
HEADER_TIMEOUT = 5000
HANDSHAKE_TIMEOUT = 5000
DATA_TIMEOUT = 30000            # one 16384-byte transfer of a write took 70 ms
DATA_IN_TIMEOUT = 10000

_START = time.monotonic()
_DEBUG = bool(os.environ.get("CARTWELL_DEBUG"))


def debug(*parts):
    if _DEBUG:
        sys.stderr.write("cartwell: " + " ".join(str(p) for p in parts) + "\n")


class DockError(Exception):
    """Something went wrong that is not a refusal by the dock."""


class Refused(Exception):
    """The dock refused the job; .code is the 16-bit reason from the status."""

    def __init__(self, code):
        Exception.__init__(self, "refused (code %04x)" % code)
        self.code = code


class UsageError(Exception):
    pass


def check_budget():
    if time.monotonic() - _START > TIME_BUDGET:
        raise DockError("ran out of time")


# --------------------------------------------------------------------------
# USB transport
# --------------------------------------------------------------------------

class Status(object):
    def __init__(self, raw):
        raw = bytes(raw)
        if len(raw) < 16:
            raise DockError("short status (%d bytes)" % len(raw))
        self.raw = raw
        self.opcode = raw[0]
        self.code = (raw[1] << 8) | raw[2]
        self.busy = raw[11] != 0
        self.tag = struct.unpack(">I", raw[12:16])[0]

    def __repr__(self):
        return self.raw.hex()


class Dock(object):
    def __init__(self):
        try:
            import usb.core
            import usb.util
        except ImportError as exc:      # pragma: no cover
            raise DockError("pyusb is not available: %s" % exc)
        self._core = usb.core
        self._util = usb.util
        self.dev = None
        self.ep_out = EP_OUT_DEFAULT
        self.ep_in = EP_IN_DEFAULT
        self.tag = struct.unpack(">I", os.urandom(4))[0]
        self.locked = False
        self.open()

    # -- opening and closing -------------------------------------------------

    def open(self):
        core, util = self._core, self._util
        dev = core.find(idVendor=VID, idProduct=PID)
        if dev is None:
            raise DockError("no Cartwell CW-2 dock (USB %04x:%04x) found" % (VID, PID))
        try:
            if dev.is_kernel_driver_active(INTERFACE):
                dev.detach_kernel_driver(INTERFACE)
        except Exception:               # not supported, or nothing bound: fine
            pass
        try:
            cfg = dev.get_active_configuration()
        except core.USBError as exc:
            if (getattr(exc, "errno", None) is not None
                    or getattr(exc, "backend_error_code", None) is not None):
                raise DockError("cannot open the dock: %s" % exc)
            # pyusb's "Configuration not set": the dock is not configured
            # (Linux normally does that at plug-in time).
            dev.set_configuration()
            cfg = dev.get_active_configuration()
        try:
            intf = cfg[(INTERFACE, 0)]
            for ep in intf:
                if (ep.bmAttributes & 0x03) != 0x02:        # bulk only
                    continue
                if ep.bEndpointAddress & 0x80:
                    self.ep_in = ep.bEndpointAddress
                else:
                    self.ep_out = ep.bEndpointAddress
        except Exception:
            self.ep_out, self.ep_in = EP_OUT_DEFAULT, EP_IN_DEFAULT
        try:
            util.claim_interface(dev, INTERFACE)
        except core.USBError as exc:
            raise DockError("cannot claim the dock's interface: %s" % exc)
        self.dev = dev

    def close(self):
        dev, self.dev = self.dev, None
        if dev is None:
            return
        try:
            self._util.release_interface(dev, INTERFACE)
        except Exception:
            pass
        try:
            self._util.dispose_resources(dev)
        except Exception:
            pass

    # -- error classification ------------------------------------------------

    def _is_stall(self, exc):
        return (getattr(exc, "errno", None) == errno.EPIPE
                or getattr(exc, "backend_error_code", None) == -9)

    def _is_timeout(self, exc):
        return (getattr(exc, "errno", None) == errno.ETIMEDOUT
                or getattr(exc, "backend_error_code", None) == -7)

    def _is_gone(self, exc):
        return (getattr(exc, "errno", None) == errno.ENODEV
                or getattr(exc, "backend_error_code", None) == -4)

    # -- raw transfers -------------------------------------------------------

    def status(self):
        raw = self.dev.ctrl_transfer(0xC1, 0x85, 0, 0, 16, CTRL_TIMEOUT)
        st = Status(raw)
        debug("status", st)
        return st

    def _bulk_out(self, data, timeout):
        n = self.dev.write(self.ep_out, data, timeout)
        if n != len(data):
            # pyusb reports a transfer that timed out half-way like this
            raise self._core.USBError("short bulk write (%d of %d bytes)" % (n, len(data)),
                                      -7, errno.ETIMEDOUT)

    def _bulk_in(self, size, timeout):
        return bytes(self.dev.read(self.ep_in, size, timeout))

    def recover(self):
        """What the vendor program does after every refusal: clear the halt on
        both endpoints, then vendor request 41 13.  Afterwards the status
        reads all zero and the dock takes commands again."""
        debug("recover")
        for step in (lambda: self.dev.clear_halt(self.ep_out),
                     lambda: self.dev.clear_halt(self.ep_in),
                     lambda: self.dev.ctrl_transfer(0x41, 0x13, 0, 0, None, CTRL_TIMEOUT)):
            try:
                step()
            except Exception as exc:
                debug("recover step failed:", exc)

    # -- one command ---------------------------------------------------------

    def command(self, opcode, args=b"", out=None, in_len=0):
        """Run one command.  Returns the bytes read (b"" if no IN data).
        Raises Refused if the dock refuses it (after tidying up)."""
        check_budget()
        tag = self.tag
        self.tag = (self.tag + 1) & 0xFFFFFFFF
        if out is not None:
            dlen = len(out)
        else:
            dlen = in_len
        header = (struct.pack(">I", dlen) + args + bytes(16 - len(args))
                  + struct.pack(">I", tag) + bytes([len(args), 0, 0, opcode]) + MAGIC)
        debug("command", header.hex())

        failed = None           # None, "stall", "timeout" or "short"
        data = bytearray()
        core = self._core
        try:
            self._bulk_out(header, HEADER_TIMEOUT)
        except core.USBError as exc:
            if self._is_gone(exc):
                raise DockError("the dock went away: %s" % exc)
            # Never seen in the recordings (the dock takes the header even
            # while it restarts).  An endpoint left halted by someone else is
            # the likely cause: tidy up and try the header once more.
            debug("header failed:", exc)
            if not self._is_stall(exc):
                failed = "timeout"
            else:
                self.recover()
                try:
                    self._bulk_out(header, HEADER_TIMEOUT)
                except core.USBError as exc2:
                    if self._is_gone(exc2):
                        raise DockError("the dock went away: %s" % exc2)
                    failed = "stall" if self._is_stall(exc2) else "timeout"
                    debug("header failed again:", exc2)

        if failed is None:
            try:
                if out is not None and dlen:
                    view = memoryview(out)
                    pos = 0
                    while pos < dlen:
                        n = min(CHUNK, dlen - pos)
                        self._bulk_out(bytes(view[pos:pos + n]), DATA_TIMEOUT)
                        pos += n
                elif out is None and dlen:
                    while len(data) < dlen:
                        n = min(CHUNK, dlen - len(data))
                        got = self._bulk_in(n, DATA_IN_TIMEOUT)
                        if not got:
                            failed = "short"
                            debug("the dock sent no data (%d of %d bytes read)"
                                  % (len(data), dlen))
                            break
                        data += got
            except core.USBError as exc:
                if self._is_gone(exc):
                    raise DockError("the dock went away: %s" % exc)
                failed = "stall" if self._is_stall(exc) else "timeout"
                debug("data stage failed:", exc)

        # Status: wait until the dock has finished the command.
        st = self._wait_done(opcode, tag)
        ours = st.opcode == opcode and st.tag == tag

        # Closing handshake, in the direction opposite to the data.
        if failed is None:
            try:
                if out is None and dlen:
                    self._bulk_out(b"", HANDSHAKE_TIMEOUT)
                else:
                    self._bulk_in(512, HANDSHAKE_TIMEOUT)
            except core.USBError as exc:
                if self._is_gone(exc):
                    raise DockError("the dock went away: %s" % exc)
                failed = "stall" if self._is_stall(exc) else "timeout"
                debug("handshake failed:", exc)

        if failed is None and ours and st.code == 0:
            return bytes(data)

        # Refused (or something went wrong): read the reason, tidy up.
        try:
            st2 = self.status()
        except core.USBError:
            st2 = st
        self.recover()
        ours2 = st2.opcode == opcode and st2.tag == tag
        code = 0
        if ours2 and st2.code:
            code = st2.code
        elif ours and st.code:
            code = st.code
        if code:
            self.locked = False     # as recorded: nothing more is sent after 41 13
            raise Refused(code)
        if not ours2:
            # The dock no longer remembers our command: the only thing known
            # to wipe its state under a running command is a restart.
            debug("status lost our command:", st2)
            self.locked = False
            raise Refused(ERR_RESTARTING)
        raise DockError("command %02x failed (%s) without a reason, status %r"
                        % (opcode, failed or "bad status", st2))

    def _wait_done(self, opcode, tag):
        """Poll the status every 50 ms while the dock says it is busy."""
        core = self._core
        mismatches = 0
        while True:
            try:
                st = self.status()
            except core.USBError as exc:
                if self._is_gone(exc):
                    raise DockError("the dock went away: %s" % exc)
                raise DockError("cannot read the status: %s" % exc)
            if st.opcode != opcode or st.tag != tag:
                # Not (yet?) about our command.  Give it a moment, then give up
                # and let the caller sort it out.
                mismatches += 1
                if mismatches > 20:
                    return st
                time.sleep(0.01)
                continue
            if not st.busy:
                return st
            check_budget()
            time.sleep(POLL_INTERVAL)

    # -- building blocks -----------------------------------------------------

    def settle(self):
        """The vendor program reads the status once before any job that changes
        the storage.  If the dock is still busy, wait; if a refusal was left
        untidied by someone else, tidy it up."""
        try:
            st = self.status()
            while st.busy:
                check_budget()
                time.sleep(POLL_INTERVAL)
                st = self.status()
        except self._core.USBError as exc:
            debug("cannot read the status before the job:", exc)
            return
        if st.code:
            self.recover()

    def read_mem(self, address, length):
        return self.command(OP_READ, struct.pack("<I", address) + struct.pack(">I", length),
                            in_len=length)

    def write_mem(self, address, data):
        self.command(OP_WRITE, struct.pack("<I", address) + struct.pack(">I", len(data)),
                     out=data)

    def erase_mem(self, address, length):
        self.command(OP_ERASE, struct.pack("<I", address) + struct.pack(">I", length))

    def lock(self, on):
        self.command(OP_LOCK, bytes([LOCK_ON if on else LOCK_OFF]))
        self.locked = bool(on)

    def give_back(self):
        """Last resort, when a job dies for a reason that is not a refusal while
        the instrument is being kept off: tidy up and let the instrument back."""
        if not self.locked or self.dev is None:
            return
        self.locked = False
        try:
            self.recover()
            self.command(OP_LOCK, bytes([LOCK_OFF]))
        except Exception as exc:
            debug("could not let the instrument back:", exc)

    def arm(self):
        self.command(OP_ARM)

    def read_paged(self, base, offset, length):
        """Read `length` bytes at `offset`: the read starts on the 256-byte page
        boundary at or below the offset and the surplus is dropped."""
        start = offset - (offset % PAGE)
        lead = offset - start
        data = self.read_mem(base + start, lead + length)
        if len(data) != lead + length:
            raise DockError("short read (%d of %d bytes)" % (len(data), lead + length))
        return data[lead:]

    def serial(self):
        index = getattr(self.dev, "iSerialNumber", 3) or 3
        raw = bytes(self.dev.ctrl_transfer(0x80, 0x06, 0x0300 | index, 0x0409, 255,
                                           CTRL_TIMEOUT))
        if len(raw) < 2 or raw[1] != 0x03:
            raise DockError("bad serial number descriptor")
        end = min(raw[0], len(raw))
        return raw[2:end].decode("utf-16-le", "replace")

    def wait_ready(self, quiet, patience=None):
        """After a restart: stay quiet for a while (as the vendor program does),
        then make sure the dock answers again before returning."""
        time.sleep(quiet)
        give_up = None if patience is None else time.monotonic() + patience
        while True:
            try:
                if self.dev is None:
                    self.open()
                self.read_mem(INFO_ADDRESS, INFO_LENGTH)
                return
            except Refused as exc:
                debug("not ready yet:", exc)
            except (DockError, self._core.USBError) as exc:
                debug("not ready yet:", exc)
                self.close()
            if (time.monotonic() - _START > TIME_BUDGET
                    or (give_up is not None and time.monotonic() > give_up)):
                raise DockError("the dock did not come back")
            time.sleep(0.25)


# --------------------------------------------------------------------------
# Commands
# --------------------------------------------------------------------------

def parse_number(text, what):
    t = text.strip().lower()
    try:
        if t.startswith("0x"):
            value = int(t[2:], 16)
        else:
            value = int(t, 10)
    except ValueError:
        raise UsageError("%s must be decimal, or hexadecimal with 0x: %r" % (what, text))
    if value < 0:
        raise UsageError("%s must not be negative" % what)
    return value


def load(path):
    try:
        with open(path, "rb") as f:
            data = f.read()
    except OSError as exc:
        raise UsageError("cannot read %s: %s" % (path, exc))
    if not data:
        raise UsageError("%s is empty" % path)
    return data


def save(path, data):
    try:
        with open(path, "wb") as f:
            f.write(data)
    except OSError as exc:
        raise DockError("cannot write %s: %s" % (path, exc))


def in_region(offset, length):
    """An offset that does not fit the 24 address bits of a memory cannot be
    sent; such a place is certainly outside the cartridge."""
    if offset >= REGION_SPAN or length > 0xFFFFFFFF or offset + length > 0xFFFFFFFF:
        raise Refused(ERR_OUTSIDE)


def round_up(n, unit):
    return (n + unit - 1) // unit * unit


def _pick(candidates, low, high, unit):
    for value in candidates:
        if low <= value <= high and value % unit == 0:
            return value
    for value in candidates:
        if low <= value <= high:
            return value
    return candidates[0]


def decode_sizes(info):
    """Sizes from the 16-byte information block.

    Only one dock was recorded: 03 00 00 20 00 00 92 ba 2d aa 00 00 a0 00 02 07
    for a storage of 0x200000 and a scratchpad of 0xa000 bytes.  The plain
    reading is two big-endian byte counts, at 2..5 and 10..13.  The same
    sample also fits little-endian counts of 256-byte pages (at 2..3 and
    12..13) or little-endian byte counts at odd offsets; these readings only
    part ways for sizes the plain reading would make absurd, so the plain one
    is used unless it is absurd and another is not."""
    storage = _pick([struct.unpack(">I", info[2:6])[0],
                     struct.unpack("<H", info[2:4])[0] * 256,
                     struct.unpack("<I", info[1:5])[0]],
                    0x10000, 0x1000000, BLOCK)
    scratch = _pick([struct.unpack(">I", info[10:14])[0],
                     struct.unpack("<H", info[12:14])[0] * 256,
                     info[11] | (info[12] << 8) | (info[13] << 16)],
                    0x400, 0x100000, PAGE)
    return storage, scratch


def cmd_info(dock, argv):
    if argv:
        raise UsageError("info takes no arguments")
    info = dock.read_mem(INFO_ADDRESS, INFO_LENGTH)
    if len(info) != INFO_LENGTH:
        raise DockError("short information block")
    serial = dock.serial()
    storage, scratch = decode_sizes(info)
    return ["firmware %d.%d.%d" % (info[14], info[0], info[15]),
            "serial %s" % serial,
            "storage %d" % storage,
            "scratchpad %d" % scratch], EXIT_OK


def cmd_read(dock, argv):
    if len(argv) != 3:
        raise UsageError("read OFFSET LENGTH FILE")
    offset = parse_number(argv[0], "OFFSET")
    length = parse_number(argv[1], "LENGTH")
    in_region(offset, length)
    data = dock.read_paged(BASE_STORAGE, offset, length) if length else b""
    save(argv[2], data)
    return ["read %d bytes at 0x%08x, sha256 %s"
            % (length, offset, hashlib.sha256(data).hexdigest())], EXIT_OK


def cmd_scratch_read(dock, argv):
    if len(argv) != 3:
        raise UsageError("scratch-read OFFSET LENGTH FILE")
    offset = parse_number(argv[0], "OFFSET")
    length = parse_number(argv[1], "LENGTH")
    in_region(offset, length)
    data = dock.read_paged(BASE_SCRATCH, offset, length) if length else b""
    save(argv[2], data)
    return ["scratchpad: read %d bytes at 0x%08x, sha256 %s"
            % (length, offset, hashlib.sha256(data).hexdigest())], EXIT_OK


def cmd_verify(dock, argv):
    if len(argv) != 2:
        raise UsageError("verify OFFSET FILE")
    offset = parse_number(argv[0], "OFFSET")
    want = load(argv[1])
    in_region(offset, len(want))
    have = dock.read_paged(BASE_STORAGE, offset, len(want))
    if have == want:
        return ["match"], EXIT_OK
    first = next(i for i in range(len(want)) if have[i] != want[i])
    return ["differs at 0x%08x" % (offset + first)], EXIT_DIFFERS


def cmd_erase(dock, argv):
    if len(argv) != 2:
        raise UsageError("erase OFFSET LENGTH")
    offset = parse_number(argv[0], "OFFSET")
    length = parse_number(argv[1], "LENGTH")
    in_region(offset, length)
    dock.settle()
    dock.lock(True)
    dock.arm()
    dock.erase_mem(BASE_STORAGE + offset, length)
    dock.lock(False)
    return ["erased %d bytes at 0x%08x" % (length, offset)], EXIT_OK


def cmd_write(dock, argv):
    if len(argv) != 2:
        raise UsageError("write OFFSET FILE")
    offset = parse_number(argv[0], "OFFSET")
    data = load(argv[1])
    in_region(offset, len(data))
    # Whole 256-byte pages; ff around the file leaves what is there untouched
    # (writing can only clear bits).
    start = offset - (offset % PAGE)
    lead = offset - start
    total = round_up(lead + len(data), PAGE)
    padded = b"\xff" * lead + data + b"\xff" * (total - lead - len(data))
    dock.settle()
    dock.write_mem(BASE_STORAGE + start, padded)
    return ["wrote %d bytes at 0x%08x" % (len(data), offset)], EXIT_OK


def cmd_store(dock, argv):
    if len(argv) != 2:
        raise UsageError("store OFFSET FILE")
    offset = parse_number(argv[0], "OFFSET")
    data = load(argv[1])
    in_region(offset, len(data))
    padded = data + b"\xff" * (round_up(len(data), PAGE) - len(data))
    dock.settle()
    dock.lock(True)
    dock.arm()
    dock.erase_mem(BASE_STORAGE + offset, round_up(len(data), BLOCK))
    dock.write_mem(BASE_STORAGE + offset, padded)
    back = dock.read_mem(BASE_STORAGE + offset, len(data))
    dock.lock(False)
    if back != data:
        first = next((i for i in range(min(len(back), len(data))) if back[i] != data[i]),
                     min(len(back), len(data)))
        raise DockError("the stored file does not read back right (first difference at 0x%08x)"
                        % (offset + first))
    return ["stored %d bytes at 0x%08x" % (len(data), offset)], EXIT_OK


def cmd_scratch_write(dock, argv):
    if len(argv) != 2:
        raise UsageError("scratch-write OFFSET FILE")
    offset = parse_number(argv[0], "OFFSET")
    data = load(argv[1])
    in_region(offset, len(data))
    dock.write_mem(BASE_SCRATCH + offset, data)
    return ["scratchpad: wrote %d bytes at 0x%08x" % (len(data), offset)], EXIT_OK


def cmd_restart(dock, argv):
    if argv:
        raise UsageError("restart takes no arguments")
    dock.command(OP_RESTART, RESTART_ARGS)
    dock.wait_ready(RESTART_WAIT)
    return ["restarted"], EXIT_OK


COMMANDS = {
    "info": cmd_info,
    "read": cmd_read,
    "erase": cmd_erase,
    "write": cmd_write,
    "store": cmd_store,
    "verify": cmd_verify,
    "scratch-write": cmd_scratch_write,
    "scratch-read": cmd_scratch_read,
    "restart": cmd_restart,
}


def main(argv):
    if len(argv) < 2 or argv[1] not in COMMANDS:
        sys.stderr.write("usage: cartwell.py {%s} [ARGUMENTS]\n" % "|".join(sorted(COMMANDS)))
        return EXIT_USAGE
    handler = COMMANDS[argv[1]]
    dock = None
    lines, status = [], EXIT_FAIL
    try:
        try:
            dock = Dock()
            lines, status = handler(dock, argv[2:])
        except Refused as exc:
            text = REFUSALS.get(exc.code)
            if text is None:
                raise DockError("the dock refused with an unknown reason %04x" % exc.code)
            lines, status = [text], EXIT_REFUSED
            if exc.code == ERR_RESTARTING and dock is not None and dock.dev is not None:
                # Do not hand the dock to the next program before it is back.
                try:
                    dock.wait_ready(RESTARTING_REFUSAL_WAIT, READY_PATIENCE_REFUSAL)
                except Exception as exc2:
                    debug("waiting for the restart to finish failed:", exc2)
    except UsageError as exc:
        sys.stderr.write("cartwell: %s\n" % exc)
        lines, status = [], EXIT_USAGE
    except DockError as exc:
        sys.stderr.write("cartwell: %s\n" % exc)
        lines, status = [], EXIT_FAIL
    except Exception as exc:        # USB errors and anything unforeseen
        sys.stderr.write("cartwell: %s: %s\n" % (type(exc).__name__, exc))
        lines, status = [], EXIT_FAIL
    finally:
        if dock is not None:
            if status in (EXIT_FAIL, EXIT_USAGE):
                dock.give_back()
            dock.close()
    if lines:
        sys.stdout.write("".join(line + "\n" for line in lines))
        sys.stdout.flush()
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv))
