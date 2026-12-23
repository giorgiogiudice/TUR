#!/usr/bin/env python3
"""Linux driver for the Larchmont Test Systems Cartwell CW-2 dock (USB 1209:000f).

    python3 cartwell.py COMMAND [ARGUMENTS]

Commands: info, erase, write, store, read, verify, scratch-write,
scratch-read, restart.  See NOTES.md for how the protocol was worked out
from the recordings.  Needs pyusb (python3-usb) over libusb-1.0.

Protocol in short (everything below was taken from the recordings):

* A job is one 32-byte command block on bulk OUT endpoint 0x09:

      0..3    number of data bytes that follow / are expected, big-endian
      4..19   parameters (16 bytes, zero padded):
                address, little-endian 32 bit   (bytes 4..7)
                length,  big-endian 32 bit      (bytes 8..11)
                a third big-endian word         (bytes 12..15, restart only)
      20..23  tag, big-endian; echoed in the status
      24      number of parameter bytes used (0, 1, 8 or 12)
      25..26  zero
      27      opcode
      28..31  signature bc 74 c0 cf

* then the data, if any (bulk IN 0x86 for a read, bulk OUT 0x09 for a
  write), in transfers of at most 16384 bytes;
* then the 16-byte status, by a vendor control request (c1 85): byte 0 the
  opcode, bytes 1..2 a refusal code (0 = none), byte 11 = 1 while the dock
  is still working (poll every 50 ms), bytes 12..15 the tag;
* then an empty packet in the direction opposite to the data (bulk OUT
  after a read; bulk IN after a write or a job without data).

When the dock refuses a job it stalls the data or the closing packet and
the status carries the reason.  The Windows program then reads the status
again, clears both halts and sends the vendor request 41 13; so do we.
"""

import errno
import hashlib
import os
import struct
import sys
import time

VID, PID = 0x1209, 0x000F
EP_OUT, EP_IN = 0x09, 0x86
SIGNATURE = bytes.fromhex("bc74c0cf")

OP_READ = 0xE0      # read memory                (address, length) -> data in
OP_PROGRAM = 0x2E   # write memory               (address, length) <- data out
OP_ERASE = 0x4F     # erase blocks               (address, length)
OP_HOLD = 0x2B      # keep the instrument off    (1 byte: ea = hold, 00 = let go)
OP_ARM = 0x67       # sent between hold and erase (no parameters)
OP_RESTART = 0x3E   # restart the dock           (0, 0, 400)

HOLD_ON, HOLD_OFF = b"\xea", b"\x00"
RESTART_PARAM = 400

BASE_STORAGE = 0xDF000000
BASE_SCRATCH = 0x3A000000
ADDR_INFO = 0x9A001860
INFO_LEN = 16

BLOCK = 4096        # erase unit of the storage
PAGE = 256          # storage is programmed, and read, from page boundaries
CHUNK = 16384       # largest single bulk transfer the Windows driver used

REQ_STATUS = (0xC1, 0x85)   # vendor, interface, IN, 16 bytes
REQ_RESET = (0x41, 0x13)    # vendor, interface, OUT, no data

CODE_BOUNDARY = 0x7EF0
CODE_OUTSIDE = 0x52D7
CODE_INSTRUMENT = 0xE5B5
CODE_RESTARTING = 0xC91F
REFUSALS = {
    CODE_BOUNDARY: "refused: not on a block boundary",
    CODE_OUTSIDE: "refused: outside the cartridge",
    CODE_INSTRUMENT: "refused: the instrument was writing at the same time",
    CODE_RESTARTING: "refused: the cartridge is restarting",
}

POLL_INTERVAL = 0.05        # the Windows program polls the status every 50 ms
RESTART_WAIT = 1.0          # ... and waits 1.0 s after asking for a restart
T_CTRL = 5000               # timeouts, milliseconds
T_CMD = 5000
T_ACK = 5000
T_DATA = 30000
TIME_LIMIT = 115.0          # seconds; the contract allows 120 per command

EXIT_OK, EXIT_FAIL, EXIT_USAGE, EXIT_REFUSED, EXIT_DIFFERS = 0, 1, 2, 5, 7

_started = time.monotonic()


class Refused(Exception):
    """The dock refused the job (code = bytes 1..2 of the status, 0 if unknown)."""

    def __init__(self, code):
        Exception.__init__(self, "dock refused the job, code %04x" % code)
        self.code = code


class Failure(Exception):
    """Anything else that went wrong."""


class Usage(Exception):
    pass


def log(msg):
    sys.stderr.write("cartwell: %s\n" % msg)


# ---------------------------------------------------------------- USB layer

def usb_error_class():
    import usb.core
    return usb.core.USBError


def open_device():
    """Find the one dock and return the pyusb device, interface claimed."""
    import usb.core
    import usb.util

    dev = usb.core.find(idVendor=VID, idProduct=PID)
    if dev is None:
        raise Failure("no Cartwell CW-2 dock (USB %04x:%04x) found" % (VID, PID))
    try:
        if dev.is_kernel_driver_active(0):
            dev.detach_kernel_driver(0)
    except (NotImplementedError, usb.core.USBError):
        pass
    # The kernel has already configured the dock; setting the configuration
    # again is not something the Windows driver did, so only do it if the
    # dock really is unconfigured.
    try:
        dev.get_active_configuration()
    except usb.core.USBError:
        dev.set_configuration()
    try:
        usb.util.claim_interface(dev, 0)
    except usb.core.USBError as exc:
        raise Failure("cannot claim the dock's interface: %s" % exc)
    return dev


def close_device(dev):
    try:
        import usb.util
        usb.util.dispose_resources(dev)
    except Exception:
        pass


def bulk_endpoints(dev):
    """The dock's two bulk endpoints.  The recorded dock has OUT 0x09 and
    IN 0x86; look them up anyway in case another unit numbers them
    differently, and fall back to the recorded ones."""
    try:
        outs, ins = [], []
        for ep in dev.get_active_configuration()[(0, 0)]:
            if ep.bmAttributes & 0x03 == 0x02:
                (ins if ep.bEndpointAddress & 0x80 else outs).append(ep.bEndpointAddress)
        if len(outs) == 1 and len(ins) == 1:
            return outs[0], ins[0]
    except Exception:
        pass
    return EP_OUT, EP_IN


class Status(object):
    def __init__(self, raw):
        raw = bytes(raw)
        self.raw = raw
        self.ok = len(raw) >= 16
        raw = raw.ljust(16, b"\0")
        self.op = raw[0]
        self.code = (raw[1] << 8) | raw[2]
        self.busy = raw[11] != 0
        self.tag = struct.unpack(">I", raw[12:16])[0]


class Dock(object):
    def __init__(self, dev):
        self.dev = dev
        self.ep_out, self.ep_in = bulk_endpoints(dev)
        self.usb_error = usb_error_class()
        self.tag = struct.unpack(">I", os.urandom(4))[0]
        self.holding = False

    # -- small pieces

    def _check_time(self):
        if time.monotonic() - _started > TIME_LIMIT:
            raise Failure("out of time")

    def status(self):
        raw = self.dev.ctrl_transfer(REQ_STATUS[0], REQ_STATUS[1], 0, 0, 16, timeout=T_CTRL)
        return Status(raw)

    def wait_idle(self):
        """What the Windows program does before a job that changes the
        storage: read the status; here we also wait if it says busy."""
        st = self.status()
        while st.busy:
            self._check_time()
            time.sleep(POLL_INTERVAL)
            st = self.status()
        return st

    def recover(self):
        """After a refusal: status, clear both halts, vendor reset 41 13.
        Returns the status read (or None)."""
        st = None
        try:
            st = self.status()
        except self.usb_error as exc:
            log("status during recovery failed: %s" % exc)
        for ep in (self.ep_out, self.ep_in):
            try:
                self.dev.clear_halt(ep)
            except self.usb_error as exc:
                log("clearing the halt of endpoint %02x failed: %s" % (ep, exc))
        try:
            self.dev.ctrl_transfer(REQ_RESET[0], REQ_RESET[1], 0, 0, None, timeout=T_CTRL)
        except self.usb_error as exc:
            log("reset request failed: %s" % exc)
        self.holding = False
        return st

    def _read_data(self, n):
        buf = bytearray()
        while len(buf) < n:
            want = min(CHUNK, n - len(buf))
            got = bytes(self.dev.read(self.ep_in, want, timeout=T_DATA))
            buf += got
            if len(got) < want:
                break
        return bytes(buf)

    def _write_data(self, data):
        view = memoryview(data)
        pos = 0
        while pos < len(view):
            chunk = bytes(view[pos:pos + CHUNK])
            done = self.dev.write(self.ep_out, chunk, timeout=T_DATA)
            if done != len(chunk):
                raise self.usb_error("short write (%r of %d bytes)" % (done, len(chunk)))
            pos += len(chunk)

    def _poll(self, op, tag, patient):
        """Read the status until the dock has finished the job `tag`."""
        strays = 0
        while True:
            st = self.status()
            if st.ok and st.tag == tag and st.op == op:
                if not st.busy or not patient:
                    return st, True
            else:
                # Not (yet) the status of our job.
                strays += 1
                if not patient or strays > 20:
                    return st, False
            self._check_time()
            time.sleep(POLL_INTERVAL)

    # -- one job

    def job(self, op, params=b"", out=None, in_len=0):
        """Run one job; return the data read (b'' if none).  Raises Refused."""
        if len(params) > 16:
            raise Failure("internal: parameters too long")
        self.tag = (self.tag + 1) & 0xFFFFFFFF
        tag = self.tag
        nbytes = in_len if in_len else (len(out) if out else 0)
        block = (struct.pack(">I", nbytes) + params.ljust(16, b"\0") +
                 struct.pack(">I", tag) + bytes([len(params), 0, 0, op]) + SIGNATURE)

        failed = None
        data = b""
        try:
            done = self.dev.write(self.ep_out, block, timeout=T_CMD)
            if done != len(block):
                raise self.usb_error("short write of the command block")
            if in_len:
                data = self._read_data(in_len)
            elif out:
                self._write_data(out)
        except self.usb_error as exc:
            failed = exc
            log("transfer failed: %s" % exc)

        st, mine = None, False
        try:
            st, mine = self._poll(op, tag, patient=failed is None)
        except self.usb_error as exc:
            failed = exc
            log("status request failed: %s" % exc)

        if failed is None:
            try:
                if in_len:
                    self.dev.write(self.ep_out, b"", timeout=T_ACK)
                else:
                    self.dev.read(self.ep_in, 512, timeout=T_ACK)
            except self.usb_error as exc:
                failed = exc
                log("closing packet failed: %s" % exc)

        code = st.code if mine else 0
        if failed is not None or code or not mine:
            st2 = self.recover()
            if not code and st2 is not None and st2.ok:
                code = st2.code
            if not code and st is not None and st.ok:
                code = st.code
            raise Refused(code)
        if in_len and len(data) != in_len:
            self.recover()
            raise Failure("the dock sent %d bytes instead of %d" % (len(data), in_len))
        return data

    # -- jobs by name

    @staticmethod
    def _place(base, offset, length):
        addr = base + offset
        if offset < 0 or length < 0 or addr + length > 0x100000000 or length > 0xFFFFFFFF:
            # Cannot even be put into a command block.
            raise Refused(CODE_OUTSIDE)
        return struct.pack("<I", addr) + struct.pack(">I", length)

    def fits(self, base, offset, length):
        """Refuse, before anything is sent, a place that cannot be written
        into a command block at all.  Everything else is for the dock to
        accept or refuse."""
        self._place(base, offset, length)

    def read(self, base, offset, length, align=True):
        """Read `length` bytes at `offset` of a memory.  The Windows program
        starts every read on a 256-byte boundary and drops the bytes before
        the wanted ones."""
        if length == 0:
            return b""
        lead = offset % PAGE if align else 0
        total = lead + length
        data = self.job(OP_READ, self._place(base, offset - lead, total), in_len=total)
        return data[lead:]

    def program_storage(self, offset, data):
        """Write into the storage: whole 256-byte pages, padded with ff
        (which changes nothing: writing can only clear bits)."""
        lead = offset % PAGE
        total = lead + len(data)
        tail = (-total) % PAGE
        padded = b"\xff" * lead + data + b"\xff" * tail
        self.job(OP_PROGRAM, self._place(BASE_STORAGE, offset - lead, len(padded)), out=padded)

    def write_scratch(self, offset, data):
        self.job(OP_PROGRAM, self._place(BASE_SCRATCH, offset, len(data)), out=data)

    def hold(self):
        self.job(OP_HOLD, HOLD_ON)
        self.holding = True

    def release(self):
        self.job(OP_HOLD, HOLD_OFF)
        self.holding = False

    def erase(self, offset, length):
        self.job(OP_ARM)
        self.job(OP_ERASE, self._place(BASE_STORAGE, offset, length))

    def info_block(self):
        return self.job(OP_READ, self._place(ADDR_INFO, 0, INFO_LEN), in_len=INFO_LEN)

    def serial(self):
        index = getattr(self.dev, "iSerialNumber", 0) or 3
        raw = bytes(self.dev.ctrl_transfer(0x80, 0x06, 0x0300 | index, 0x0409, 255, timeout=T_CTRL))
        if len(raw) < 2 or raw[1] != 0x03:
            raise Failure("bad serial number descriptor")
        n = min(raw[0], len(raw))
        return raw[2:n].decode("utf-16-le", "replace")


# ------------------------------------------------------------ the commands

def parse_info(raw):
    """16 bytes read at 9a001860, e.g. 03 00 00 20 00 00 92 ba 2d aa 00 00 a0 00 02 07
    for firmware 2.3.7, storage 0x200000, scratchpad 0xa000."""
    firmware = "%d.%d.%d" % (raw[14], raw[0], raw[15])
    storage = struct.unpack(">I", raw[2:6])[0]
    scratch = struct.unpack(">I", raw[10:14])[0]
    # Only one unit was recorded, and its sizes read the same in two ways.
    # Should the big-endian reading give nonsense on another unit, fall back
    # to the other reading that fits the recorded unit.
    if storage == 0 or storage % BLOCK or storage > 0x08000000:
        alt = struct.unpack("<I", raw[1:5])[0]
        if alt and alt % BLOCK == 0 and alt <= 0x08000000:
            storage = alt
    if scratch == 0 or scratch > 0x01000000:
        alt = raw[11] | (raw[12] << 8) | (raw[13] << 16)
        if alt:
            scratch = alt
    return firmware, storage, scratch


def cmd_info(dock, args):
    need(args, 0)
    raw = dock.info_block()
    serial = dock.serial()
    firmware, storage, scratch = parse_info(raw)
    return ["firmware %s" % firmware,
            "serial %s" % serial,
            "storage %d" % storage,
            "scratchpad %d" % scratch], EXIT_OK


def cmd_erase(dock, args):
    need(args, 2)
    offset, length = number(args[0]), number(args[1])
    dock.fits(BASE_STORAGE, offset, length)
    dock.wait_idle()
    dock.hold()
    dock.erase(offset, length)
    dock.release()
    return ["erased %d bytes at 0x%08x" % (length, offset)], EXIT_OK


def cmd_write(dock, args):
    need(args, 2)
    offset, data = number(args[0]), load(args[1])
    dock.fits(BASE_STORAGE, offset, len(data) + PAGE)
    dock.wait_idle()
    dock.program_storage(offset, data)
    return ["wrote %d bytes at 0x%08x" % (len(data), offset)], EXIT_OK


def cmd_store(dock, args):
    need(args, 2)
    offset, data = number(args[0]), load(args[1])
    dock.fits(BASE_STORAGE, offset, len(data) + BLOCK)
    dock.wait_idle()
    dock.hold()
    dock.erase(offset, (len(data) + BLOCK - 1) // BLOCK * BLOCK)
    dock.program_storage(offset, data)
    back = dock.read(BASE_STORAGE, offset, len(data))
    dock.release()
    if back != data:
        raise Failure("stored data reads back differently at 0x%08x"
                      % (offset + first_difference(back, data)))
    return ["stored %d bytes at 0x%08x" % (len(data), offset)], EXIT_OK


def cmd_read(dock, args, base=BASE_STORAGE, prefix=""):
    need(args, 3)
    offset, length, path = number(args[0]), number(args[1]), args[2]
    data = dock.read(base, offset, length)
    save(path, data)
    return ["%sread %d bytes at 0x%08x, sha256 %s"
            % (prefix, length, offset, hashlib.sha256(data).hexdigest())], EXIT_OK


def cmd_verify(dock, args):
    need(args, 2)
    offset, data = number(args[0]), load(args[1])
    back = dock.read(BASE_STORAGE, offset, len(data))
    if back == data:
        return ["match"], EXIT_OK
    return ["differs at 0x%08x" % (offset + first_difference(back, data))], EXIT_DIFFERS


def cmd_scratch_write(dock, args):
    need(args, 2)
    offset, data = number(args[0]), load(args[1])
    dock.write_scratch(offset, data)
    return ["scratchpad: wrote %d bytes at 0x%08x" % (len(data), offset)], EXIT_OK


def cmd_scratch_read(dock, args):
    return cmd_read(dock, args, base=BASE_SCRATCH, prefix="scratchpad: ")


def cmd_restart(dock, args):
    need(args, 0)
    dock.job(OP_RESTART, struct.pack(">III", 0, 0, RESTART_PARAM))
    # The Windows program then simply waits one second.  So do we; and then
    # we make sure the dock answers again before saying so.
    time.sleep(RESTART_WAIT)
    wait_ready(dock)
    return ["restarted"], EXIT_OK


def wait_ready(dock):
    usb_error = dock.usb_error
    while True:
        try:
            dock.info_block()
            return
        except Refused as exc:
            log("dock not ready yet (code %04x)" % exc.code)
        except usb_error as exc:
            # Not seen in the recordings (the dock stays on the bus during a
            # restart), but be prepared for it to drop off and come back.
            log("dock not reachable yet: %s" % exc)
            close_device(dock.dev)
            time.sleep(0.25)
            try:
                dock.dev = open_device()
                dock.ep_out, dock.ep_in = bulk_endpoints(dock.dev)
            except (Failure, usb_error) as exc2:
                log(str(exc2))
                dock._check_time()
                continue
        dock._check_time()
        time.sleep(0.25)


COMMANDS = {
    "info": cmd_info,
    "erase": cmd_erase,
    "write": cmd_write,
    "store": cmd_store,
    "read": cmd_read,
    "verify": cmd_verify,
    "scratch-write": cmd_scratch_write,
    "scratch-read": cmd_scratch_read,
    "restart": cmd_restart,
}


# ----------------------------------------------------------------- helpers

def need(args, count):
    if len(args) != count:
        raise Usage("wrong number of arguments")


def number(text):
    t = text.strip().lower()
    try:
        if t.startswith("0x"):
            value = int(t[2:], 16)
        else:
            value = int(t, 10)
    except ValueError:
        raise Usage("not a number: %r" % text)
    if value < 0:
        raise Usage("negative number: %r" % text)
    return value


def load(path):
    try:
        with open(path, "rb") as f:
            data = f.read()
    except OSError as exc:
        raise Usage("cannot read %s: %s" % (path, exc))
    if not data:
        raise Usage("%s is empty" % path)
    return data


def save(path, data):
    try:
        with open(path, "wb") as f:
            f.write(data)
    except OSError as exc:
        raise Failure("cannot write %s: %s" % (path, exc))


def first_difference(a, b):
    n = min(len(a), len(b))
    if a[:n] == b[:n]:
        return n
    lo, hi = 0, n          # a[:lo] == b[:lo], a[:hi] != b[:hi]
    while hi - lo > 1:
        mid = (lo + hi) // 2
        if a[:mid] == b[:mid]:
            lo = mid
        else:
            hi = mid
    return lo


def usage():
    sys.stderr.write(
        "usage: python3 cartwell.py COMMAND [ARGUMENTS]\n"
        "  info\n"
        "  erase OFFSET LENGTH\n"
        "  write OFFSET FILE\n"
        "  store OFFSET FILE\n"
        "  read OFFSET LENGTH FILE\n"
        "  verify OFFSET FILE\n"
        "  scratch-write OFFSET FILE\n"
        "  scratch-read OFFSET LENGTH FILE\n"
        "  restart\n")


def run(argv):
    """Run one command; return (lines for standard output, exit status)."""
    if not argv or argv[0] not in COMMANDS:
        usage()
        return [], EXIT_USAGE
    handler = COMMANDS[argv[0]]
    args = argv[1:]
    # Look at the arguments before touching the dock.
    try:
        precheck(argv[0], args)
    except Usage as exc:
        log(str(exc))
        usage()
        return [], EXIT_USAGE

    try:
        dev = open_device()
    except Failure as exc:
        log(str(exc))
        return [], EXIT_FAIL
    except Exception as exc:            # no backend, no permission, ...
        log("cannot open the dock: %s" % exc)
        return [], EXIT_FAIL

    dock = Dock(dev)
    usb_error = dock.usb_error
    try:
        return handler(dock, args)
    except Refused as exc:
        # After a refusal by the dock, recover() has been through the reset
        # request and nothing is held.  Only a refusal of our own making
        # (a place that does not fit into a command block) can come here
        # with the instrument still held off.
        let_go(dock)
        if exc.code in REFUSALS:
            return [REFUSALS[exc.code]], EXIT_REFUSED
        if exc.code == 0:
            # A job fell over without the dock giving a reason.  The only
            # thing in the recordings that interrupts the dock is a restart.
            log("job failed without a reason from the dock; taking it for a restart")
            return [REFUSALS[CODE_RESTARTING]], EXIT_REFUSED
        log("the dock refused the job with unknown code %04x" % exc.code)
        return [], EXIT_FAIL
    except Usage as exc:
        log(str(exc))
        return [], EXIT_USAGE
    except Failure as exc:
        log(str(exc))
        let_go(dock)
        return [], EXIT_FAIL
    except usb_error as exc:
        log("USB error: %s" % exc)
        if getattr(exc, "errno", None) in (errno.ENODEV, errno.EIO, errno.EPIPE,
                                           errno.ETIMEDOUT):
            # The dock went away or stopped answering in the middle of a
            # command: again, a restart is the only known cause.
            return [REFUSALS[CODE_RESTARTING]], EXIT_REFUSED
        return [], EXIT_FAIL
    finally:
        close_device(dock.dev)


def precheck(name, args):
    counts = {"info": 0, "restart": 0, "erase": 2, "write": 2, "store": 2,
              "verify": 2, "scratch-write": 2, "read": 3, "scratch-read": 3}
    need(args, counts[name])
    if counts[name]:
        number(args[0])
    if name in ("erase", "read", "scratch-read"):
        number(args[1])
    if name in ("write", "store", "verify", "scratch-write"):
        load(args[1])


def let_go(dock):
    """Best effort: do not leave the instrument locked out after a failure
    of our own (not used after a refusal: there the reset request is what
    the Windows program relies on)."""
    if dock.holding:
        try:
            dock.release()
        except Exception as exc:
            log("could not let the instrument back: %s" % exc)


def main():
    try:
        lines, status = run(sys.argv[1:])
    except KeyboardInterrupt:
        sys.exit(130)
    out = "".join(line + "\n" for line in lines)
    if out:
        sys.stdout.write(out)
        sys.stdout.flush()
    sys.exit(status)


if __name__ == "__main__":
    main()
