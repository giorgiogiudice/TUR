#!/usr/bin/env python3
"""Linux command-line driver for the Larchmont Test Systems Cartwell CW-2 dock.

    python3 cartwell.py COMMAND [ARGUMENTS]

Written from USB recordings of the vendor's Windows program only; see
NOTES.md beside this file for the protocol as understood and the evidence.

Needs Python 3 and pyusb (python3-usb) over libusb-1.0.
"""

import hashlib
import os
import struct
import sys
import time

# --------------------------------------------------------------------------
# What the recordings show (see NOTES.md)
# --------------------------------------------------------------------------

USB_VID = 0x1209
USB_PID = 0x000F

SIGNATURE = bytes.fromhex("bc74c0cf")   # last four bytes of every command

# Opcodes (byte 27 of the 32-byte command block)
OP_READ = 0xE0        # device -> host data
OP_PROGRAM = 0x2E     # host -> device data
OP_ERASE = 0x4F       # no data, dock is busy for a while
OP_HOLD = 0x2B        # one parameter byte: 0xea = keep the instrument off, 0 = let it back
OP_PREPARE = 0x67     # no parameters; always sent between the hold and the erase
OP_RESTART = 0x3E     # twelve parameter bytes, the last four = 400

HOLD_ON = 0xEA
HOLD_OFF = 0x00
RESTART_ARG = 400

# The memories are told apart by the top byte of the (little-endian) address.
BASE_STORAGE = 0xDF000000
BASE_SCRATCH = 0x3A000000
INFO_ADDRESS = 0x9A001860
INFO_LENGTH = 16
REGION_SPAN = 0x01000000     # what fits under one top byte

BLOCK = 4096                 # erase block
PAGE = 256                   # programming / reading granule of the storage
CHUNK = 16384                # largest single bulk transfer the vendor made

# Vendor control requests on the interface
REQ_STATUS = 0x85            # bmRequestType 0xc1, 16 bytes back
REQ_RESET = 0x13             # bmRequestType 0x41, no data

# Error codes (status bytes 1..2) and what the vendor program printed
REFUSALS = {
    0x7EF0: "refused: not on a block boundary",
    0x52D7: "refused: outside the cartridge",
    0xE5B5: "refused: the instrument was writing at the same time",
    0xC91F: "refused: the cartridge is restarting",
}
ERR_OUTSIDE = 0x52D7
ERR_RESTARTING = 0xC91F

EXIT_OK = 0
EXIT_FAIL = 1
EXIT_USAGE = 2
EXIT_REFUSED = 5
EXIT_DIFFERS = 7

POLL_INTERVAL = 0.05         # the vendor polled the status every 50 ms
BUSY_LIMIT = 112.0           # give up polling after this long (commands must end within 120 s)
CTRL_TIMEOUT_MS = 2000
BULK_TIMEOUT_MS = 10000      # one transfer; a 16 KiB chunk took about 70 ms when recorded
# After a restart command the vendor program stayed silent for 1.0 s, and the
# next program's first transfer came 1.73 s after the command; after a
# "restarting" refusal the next transfer came 2.73 s later.  Those are the
# earliest moments at which the recordings show the dock answering again, so
# stay silent that long, then check that it does answer.
RESTART_WAIT = 1.75
RESTART_REFUSED_WAIT = 2.75
# If it does not, ask again after growing pauses (seconds).  The later pauses
# are longer than the longest recorded restart, in case asking a restarting
# dock sets its restart back.
READY_RETRIES = (1.0, 2.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0)


def log(*parts):
    print("cartwell:", *parts, file=sys.stderr, flush=True)


class Refused(Exception):
    """The dock refused the job; code is its 16-bit error code."""

    def __init__(self, code):
        Exception.__init__(self, "dock refused, code 0x%04x" % code)
        self.code = code


class Failure(Exception):
    """Anything else that went wrong."""


class UsageError(Exception):
    pass


class Status(object):
    def __init__(self, raw):
        raw = bytes(raw)
        if len(raw) < 16:
            raise Failure("short status (%d bytes)" % len(raw))
        self.raw = raw
        self.opcode = raw[0]
        self.error = (raw[1] << 8) | raw[2]
        self.busy = raw[11] != 0
        self.tag = struct.unpack(">I", raw[12:16])[0]


def initial_tag():
    return struct.unpack(">I", os.urandom(4))[0]


class Dock(object):
    def __init__(self):
        import usb.core
        import usb.util
        self.usb_core = usb.core
        self.usb_util = usb.util
        self.USBError = usb.core.USBError

        dev = usb.core.find(idVendor=USB_VID, idProduct=USB_PID)
        if dev is None:
            raise Failure("no Cartwell CW-2 dock (USB %04x:%04x) found" % (USB_VID, USB_PID))
        self.dev = dev

        # Do not disturb a dock that is already configured: the vendor
        # program sent nothing at all before its first command.
        try:
            cfg = dev.get_active_configuration()
        except Exception:
            dev.set_configuration()
            cfg = dev.get_active_configuration()

        self.intf_number = 0
        self.ep_out = 0x09
        self.ep_in = 0x86
        try:
            for intf in cfg:
                outs, ins = [], []
                for ep in intf:
                    if usb.util.endpoint_type(ep.bmAttributes) != usb.util.ENDPOINT_TYPE_BULK:
                        continue
                    if usb.util.endpoint_direction(ep.bEndpointAddress) == usb.util.ENDPOINT_IN:
                        ins.append(ep.bEndpointAddress)
                    else:
                        outs.append(ep.bEndpointAddress)
                if outs and ins:
                    self.intf_number = intf.bInterfaceNumber
                    self.ep_out = outs[0]
                    self.ep_in = ins[0]
                    break
        except Exception as exc:          # keep the recorded endpoint numbers
            log("could not walk the descriptors (%s); using the recorded endpoints" % exc)

        try:
            if dev.is_kernel_driver_active(self.intf_number):
                dev.detach_kernel_driver(self.intf_number)
        except Exception:
            pass
        try:
            usb.util.claim_interface(dev, self.intf_number)
        except Exception as exc:
            raise Failure("cannot claim the dock's interface: %s" % exc)

        self.tag = initial_tag()
        self.holding = False

    def close(self):
        try:
            self.usb_util.dispose_resources(self.dev)
        except Exception:
            pass

    # ---- raw transfers ---------------------------------------------------

    def _bulk_out(self, data, timeout=BULK_TIMEOUT_MS):
        data = bytes(data)
        n = self.dev.write(self.ep_out, data, timeout)
        if n != len(data):
            raise Failure("short bulk write (%d of %d bytes)" % (n, len(data)))

    def _bulk_in(self, length, timeout=BULK_TIMEOUT_MS):
        return bytes(bytearray(self.dev.read(self.ep_in, length, timeout)))

    def status(self):
        raw = self.dev.ctrl_transfer(0xC1, REQ_STATUS, 0, self.intf_number, 16, CTRL_TIMEOUT_MS)
        return Status(bytearray(raw))

    def poll_status(self, limit=BUSY_LIMIT):
        """Read the status, and again every 50 ms for as long as the dock is busy."""
        deadline = time.monotonic() + limit
        st = self.status()
        while st.busy:
            if time.monotonic() > deadline:
                raise Failure("the dock stayed busy for more than %d s" % limit)
            time.sleep(POLL_INTERVAL)
            st = self.status()
        return st

    def recover(self):
        """What the vendor program did after every refusal: un-stall both
        endpoints, then the vendor reset request.  Afterwards the status
        reads all zeros and the dock takes commands again."""
        for ep in (self.ep_out, self.ep_in):
            try:
                self.dev.clear_halt(ep)
            except Exception as exc:
                log("clear halt on endpoint 0x%02x failed: %s" % (ep, exc))
        try:
            self.dev.ctrl_transfer(0x41, REQ_RESET, 0, self.intf_number, None, CTRL_TIMEOUT_MS)
        except Exception as exc:
            log("reset request failed: %s" % exc)
        self.holding = False

    # ---- one command -----------------------------------------------------

    def command(self, opcode, params=b"", nparams=None, data_out=None, data_in=0):
        """Run one command the way the vendor program did.

        32-byte block on the bulk OUT endpoint, then the data (if any),
        then the status over the control endpoint (polled while busy),
        then the closing empty packet: from the host after device-to-host
        data, from the dock otherwise.  Returns the data read (bytes).
        """
        if nparams is None:
            nparams = len(params)
        data_len = len(data_out) if data_out is not None else data_in
        tag = self.tag
        self.tag = (self.tag + 1) & 0xFFFFFFFF
        block = (struct.pack(">I", data_len)
                 + bytes(params).ljust(16, b"\0")
                 + struct.pack(">I", tag)
                 + bytes((nparams, 0, 0, opcode))
                 + SIGNATURE)
        assert len(block) == 32

        failed = None        # a transfer that did not go through
        got = bytearray()
        try:
            self._bulk_out(block)
            if data_out is not None:
                for pos in range(0, len(data_out), CHUNK):
                    self._bulk_out(data_out[pos:pos + CHUNK])
            elif data_in:
                while len(got) < data_in:
                    want = min(CHUNK, data_in - len(got))
                    part = self._bulk_in(want)
                    got += part
                    if len(part) < want:
                        break
        except self.USBError as exc:
            failed = exc
        except Failure as exc:
            failed = exc

        try:
            st = self.poll_status()
        except self.USBError as exc:
            self.recover()
            raise Failure("cannot read the dock's status: %s" % exc)
        except Failure:
            self.recover()
            raise

        if failed is None:
            try:
                if data_in:
                    self._bulk_out(b"")
                else:
                    self._bulk_in(512)
            except self.USBError as exc:
                failed = exc
            except Failure as exc:
                failed = exc

        short = bool(data_in) and len(got) != data_in
        if failed is not None or st.error or short:
            code = st.error
            try:
                st2 = self.status()
                code = st2.error or code
            except Exception as exc:
                log("cannot re-read the status: %s" % exc)
            self.recover()
            if code:
                raise Refused(code)
            if failed is not None:
                raise Failure("USB transfer failed without an error code from the dock: %s" % failed)
            raise Failure("the dock sent %d bytes instead of %d" % (len(got), data_in))

        if st.tag != tag or st.opcode != opcode:
            # Never seen in the recordings: the dock's status is not about
            # this command.  Do not pretend the command worked.
            blank = not any(st.raw)
            if blank and opcode == OP_RESTART:
                return bytes(got)       # a restart may well wipe the status
            self.recover()
            if blank:
                # All zeros is what the status reads after a reset: the dock
                # forgot the command while it ran, i.e. it restarted.
                log("the dock's status went blank during the command; taking that as a restart")
                raise Refused(ERR_RESTARTING)
            raise Failure("the dock's status does not belong to this command "
                          "(opcode %02x tag %08x, expected %02x %08x)"
                          % (st.opcode, st.tag, opcode, tag))
        return bytes(got)

    # ---- the dock's operations -------------------------------------------

    @staticmethod
    def _addr_params(address, length):
        return struct.pack("<I", address) + struct.pack(">I", length)

    def read_memory(self, address, length):
        return self.command(OP_READ, self._addr_params(address, length), data_in=length)

    def program(self, address, data):
        self.command(OP_PROGRAM, self._addr_params(address, len(data)), data_out=bytes(data))

    def erase(self, address, length):
        self.command(OP_ERASE, self._addr_params(address, length))

    def hold_instrument(self):
        self.command(OP_HOLD, bytes((HOLD_ON,)), nparams=1)
        self.holding = True

    def release_instrument(self):
        self.command(OP_HOLD, bytes((HOLD_OFF,)), nparams=1)
        self.holding = False

    def prepare(self):
        self.command(OP_PREPARE)

    def restart(self):
        self.command(OP_RESTART, struct.pack(">III", 0, 0, RESTART_ARG), nparams=12)

    def before_changing_storage(self):
        """The vendor program read the status once before erase, store and
        write.  In the recordings it was never busy and never held an error
        left over; if it is, wait, or clean up as after a refusal."""
        st = self.poll_status()
        if st.error:
            log("the dock still shows error 0x%04x from an earlier job; resetting" % st.error)
            self.recover()

    def read_info(self):
        return self.read_memory(INFO_ADDRESS, INFO_LENGTH)

    def serial_number(self):
        index = self.dev.iSerialNumber
        if not index:
            raise Failure("the dock has no serial number string")
        raw = bytearray(self.dev.ctrl_transfer(0x80, 0x06, 0x0300 | index, 0x0409, 255, CTRL_TIMEOUT_MS))
        if len(raw) < 2 or raw[1] != 0x03:
            raise Failure("bad serial number string descriptor")
        end = min(raw[0], len(raw))
        return bytes(raw[2:end]).decode("utf-16-le", "replace")

    def wait_until_ready(self, first_wait):
        """After a restart: stay quiet as long as the vendor program did,
        then make sure the dock answers an ordinary harmless read again."""
        time.sleep(first_wait)
        other_trouble = 0
        for pause in READY_RETRIES + (None,):
            try:
                self.read_info()
                return True
            except Refused as exc:
                if exc.code != ERR_RESTARTING:
                    log("unexpected refusal 0x%04x while waiting for the dock" % exc.code)
                    return False
            except Exception as exc:
                log("while waiting for the dock: %s" % exc)
                other_trouble += 1
                if other_trouble >= 3:
                    return False
            if pause is None:
                break
            time.sleep(pause)
        log("the dock is still not ready")
        return False


# --------------------------------------------------------------------------
# Commands
# --------------------------------------------------------------------------

def parse_number(text, what):
    t = text.strip()
    try:
        if t.lower().startswith("0x"):
            value = int(t[2:], 16)
        else:
            value = int(t, 10)
    except ValueError:
        raise UsageError("%s must be decimal or 0x hexadecimal, not %r" % (what, text))
    if value < 0:
        raise UsageError("%s must not be negative" % what)
    return value


def load_file(path):
    try:
        with open(path, "rb") as f:
            data = f.read()
    except OSError as exc:
        raise Failure("cannot read %s: %s" % (path, exc))
    if not data:
        raise Failure("%s is empty; at least one byte is needed" % path)
    return data


def save_file(path, data):
    try:
        with open(path, "wb") as f:
            f.write(data)
    except OSError as exc:
        raise Failure("cannot write %s: %s" % (path, exc))


def check_encodable(offset, length):
    """An offset has to fit under the address's top byte, which selects
    the memory; anything beyond cannot be inside the cartridge, and sending
    it would address a different memory."""
    if offset >= REGION_SPAN or length > 0xFFFFFFFF:
        raise Refused(ERR_OUTSIDE)


def read_span(dock, base, offset, length):
    """Read any span.  Like the vendor program, start the transfer on a
    256-byte boundary and drop the bytes in front."""
    check_encodable(offset, length)
    start = offset - (offset % PAGE)
    lead = offset - start
    data = dock.read_memory(base + start, lead + length)
    return data[lead:lead + length]


def page_padded(offset, data):
    """Whole 256-byte pages around data, filled with ff (which leaves the
    storage as it is, since programming can only clear bits)."""
    start = offset - (offset % PAGE)
    lead = offset - start
    total = lead + len(data)
    total += (-total) % PAGE
    return start, b"\xff" * lead + bytes(data) + b"\xff" * (total - lead - len(data))


def cmd_info(dock, args):
    if args:
        raise UsageError("info takes no arguments")
    info = dock.read_info()
    serial = dock.serial_number()
    storage = struct.unpack(">I", info[2:6])[0]
    scratch = struct.unpack(">I", info[10:14])[0]
    sys.stdout.write("firmware %d.%d.%d\n" % (info[14], info[0], info[15]))
    sys.stdout.write("serial %s\n" % serial)
    sys.stdout.write("storage %d\n" % storage)
    sys.stdout.write("scratchpad %d\n" % scratch)
    return EXIT_OK


def cmd_erase(dock, args):
    if len(args) != 2:
        raise UsageError("erase OFFSET LENGTH")
    offset = parse_number(args[0], "OFFSET")
    length = parse_number(args[1], "LENGTH")
    check_encodable(offset, length)
    dock.before_changing_storage()
    dock.hold_instrument()
    dock.prepare()
    dock.erase(BASE_STORAGE + offset, length)
    dock.release_instrument()
    sys.stdout.write("erased %d bytes at 0x%08x\n" % (length, offset))
    return EXIT_OK


def cmd_write(dock, args):
    if len(args) != 2:
        raise UsageError("write OFFSET FILE")
    offset = parse_number(args[0], "OFFSET")
    data = load_file(args[1])
    check_encodable(offset, len(data))
    start, padded = page_padded(offset, data)
    dock.before_changing_storage()
    # No hold here: the vendor program did not keep the instrument off for a
    # plain write, and the dock refuses the write if the instrument saves.
    dock.program(BASE_STORAGE + start, padded)
    sys.stdout.write("wrote %d bytes at 0x%08x\n" % (len(data), offset))
    return EXIT_OK


def cmd_store(dock, args):
    if len(args) != 2:
        raise UsageError("store OFFSET FILE")
    offset = parse_number(args[0], "OFFSET")
    data = load_file(args[1])
    check_encodable(offset, len(data))
    erase_len = len(data) + (-len(data)) % BLOCK
    start, padded = page_padded(offset, data)
    dock.before_changing_storage()
    dock.hold_instrument()
    dock.prepare()
    dock.erase(BASE_STORAGE + offset, erase_len)      # the dock refuses a bad place itself
    dock.program(BASE_STORAGE + start, padded)
    back = read_span(dock, BASE_STORAGE, offset, len(data))
    dock.release_instrument()
    if back != data:
        first = next(i for i in range(len(data)) if back[i] != data[i])
        raise Failure("stored data does not read back: first difference at 0x%08x" % (offset + first))
    sys.stdout.write("stored %d bytes at 0x%08x\n" % (len(data), offset))
    return EXIT_OK


def cmd_read(dock, args, base=BASE_STORAGE, prefix=""):
    if len(args) != 3:
        raise UsageError("read OFFSET LENGTH FILE")
    offset = parse_number(args[0], "OFFSET")
    length = parse_number(args[1], "LENGTH")
    if length == 0:
        check_encodable(offset, length)
        data = b""
    else:
        data = read_span(dock, base, offset, length)
    save_file(args[2], data)
    sys.stdout.write("%sread %d bytes at 0x%08x, sha256 %s\n"
                     % (prefix, length, offset, hashlib.sha256(data).hexdigest()))
    return EXIT_OK


def cmd_verify(dock, args):
    if len(args) != 2:
        raise UsageError("verify OFFSET FILE")
    offset = parse_number(args[0], "OFFSET")
    data = load_file(args[1])
    back = read_span(dock, BASE_STORAGE, offset, len(data))
    if back == data:
        sys.stdout.write("match\n")
        return EXIT_OK
    first = next(i for i in range(len(data)) if back[i] != data[i])
    sys.stdout.write("differs at 0x%08x\n" % (offset + first))
    return EXIT_DIFFERS


def cmd_scratch_write(dock, args):
    if len(args) != 2:
        raise UsageError("scratch-write OFFSET FILE")
    offset = parse_number(args[0], "OFFSET")
    data = load_file(args[1])
    check_encodable(offset, len(data))
    dock.program(BASE_SCRATCH + offset, data)      # byte for byte, no padding
    sys.stdout.write("scratchpad: wrote %d bytes at 0x%08x\n" % (len(data), offset))
    return EXIT_OK


def cmd_scratch_read(dock, args):
    return cmd_read(dock, args, base=BASE_SCRATCH, prefix="scratchpad: ")


def cmd_restart(dock, args):
    if args:
        raise UsageError("restart takes no arguments")
    dock.restart()
    if not dock.wait_until_ready(RESTART_WAIT):
        raise Failure("the dock took the restart command but does not answer again")
    sys.stdout.write("restarted\n")
    return EXIT_OK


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


def main(argv):
    if len(argv) < 2 or argv[1] not in COMMANDS:
        log("usage: cartwell.py {%s} [ARGUMENTS]" % "|".join(sorted(COMMANDS)))
        return EXIT_USAGE
    handler = COMMANDS[argv[1]]
    dock = None
    try:
        dock = Dock()
        code = handler(dock, argv[2:])
        sys.stdout.flush()
        return code
    except Refused as exc:
        line = REFUSALS.get(exc.code)
        if line is None:
            log("the dock refused with an unknown code 0x%04x" % exc.code)
            return EXIT_FAIL
        sys.stdout.write(line + "\n")
        sys.stdout.flush()
        if exc.code == ERR_RESTARTING and dock is not None:
            # Leave only when the dock is usable again.
            dock.wait_until_ready(RESTART_REFUSED_WAIT)
        return EXIT_REFUSED
    except UsageError as exc:
        log(str(exc))
        return EXIT_USAGE
    except Failure as exc:
        log(str(exc))
        if dock is not None and dock.holding:
            dock.recover()
        return EXIT_FAIL
    except Exception as exc:          # USB errors outside a command, and bugs
        log("%s: %s" % (type(exc).__name__, exc))
        if dock is not None and dock.holding:
            dock.recover()
        return EXIT_FAIL
    finally:
        if dock is not None:
            dock.close()


if __name__ == "__main__":
    sys.exit(main(sys.argv))
