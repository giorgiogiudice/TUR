# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
"""The guest's firmware variables: a boot entry that names Windows' boot manager.

Why TUR cannot leave this to the firmware. A guest started with fresh
firmware variables has no "Windows Boot Manager" entry, so OVMF falls back to
`EFI/BOOT/BOOTX64.EFI`. On a disk TUR shares with Windows that file can be
TUR's own shim (bootupd writes it; pull request 112 puts Windows' copy back,
and a later shim update overwrites it again), and the guest would then try
to start TUR inside the guest. So the launcher writes one entry itself,
before the guest starts: the EFI system partition by its partition GUID, and
`\\EFI\\Microsoft\\Boot\\bootmgfw.efi`, first in `BootOrder`.

The file format is edk2's variable store (MdeModulePkg/Include/Guid/
VariableFormat.h), the same one tests/iso/efivars.py reads. This module only
appends complete variables to the unused end of the store, and marks an
older variable of the same name deleted, as the firmware itself does.
"""

from __future__ import annotations

import struct
import uuid

GLOBAL = uuid.UUID("8be4df61-93ca-11d2-aa0d-00e098032b8c")
AUTH_STORE = uuid.UUID("aaf32c78-947b-439a-a180-2e144ec37792")
PLAIN_STORE = uuid.UUID("ddcf3616-3275-4164-98b6-fe85707ffe7d")
VAR_ADDED = 0x3F
VAR_DELETED = 0xFD
NV_BS_RT = 0x7
BOOTMGFW = "\\EFI\\Microsoft\\Boot\\bootmgfw.efi"


class VarsError(Exception):
    """The file is not a variable store this module can change."""


def _store(data: bytes) -> tuple[int, int, bool]:
    """(offset of the first variable, end of the store, authenticated?)."""
    for guid, auth in ((AUTH_STORE, True), (PLAIN_STORE, False)):
        at = data.find(guid.bytes_le)
        if at >= 0:
            size, = struct.unpack_from("<I", data, at + 16)
            if data[at + 20] != 0x5A or size < 28 or at + size > len(data):
                raise VarsError("the variable store header is not in the expected form")
            return at + 28, at + size, auth
    raise VarsError("no variable store found in the file")


def variables(data: bytes) -> list[dict]:
    offset, end, auth = _store(data)
    header = 60 if auth else 32
    found = []
    while offset + header <= end and data[offset:offset + 2] == b"\xaa\x55":
        state = data[offset + 2]
        attributes, = struct.unpack_from("<I", data, offset + 4)
        name_size, data_size = struct.unpack_from("<II", data, offset + (36 if auth else 8))
        guid = uuid.UUID(bytes_le=bytes(data[offset + header - 16:offset + header]))
        name_at = offset + header
        name = bytes(data[name_at:name_at + name_size]).decode("utf-16-le", "replace").rstrip("\0")
        value = bytes(data[name_at + name_size:name_at + name_size + data_size])
        following = (name_at + name_size + data_size + 3) & ~3
        found.append({"offset": offset, "next": following, "name": name, "guid": guid, "state": state,
                      "attributes": attributes, "valid": state in (VAR_ADDED, VAR_ADDED & 0xFE), "data": value})
        offset = following
    return found


def current(data: bytes) -> dict[str, bytes]:
    """Valid global variables by name."""
    return {v["name"]: v["data"] for v in variables(data) if v["valid"] and v["guid"] == GLOBAL}


def set_variable(data: bytearray, name: str, value: bytes, guid: uuid.UUID = GLOBAL,
                 attributes: int = NV_BS_RT) -> None:
    first, end, auth = _store(data)
    header = 60 if auth else 32
    existing = variables(data)
    offset = first
    if existing:
        offset = existing[-1]["next"]
    encoded = name.encode("utf-16-le") + b"\0\0"
    total = header + len(encoded) + len(value)
    padded = (total + 3) & ~3
    if offset + padded > end:
        raise VarsError("the variable store is full")
    if any(b != 0xFF for b in data[offset:offset + padded]):
        raise VarsError("the end of the variable store is not empty where it should be")
    for old in existing:
        if old["valid"] and old["name"] == name and old["guid"] == guid:
            data[old["offset"] + 2] &= VAR_DELETED
    if auth:
        head = struct.pack("<HBBIQ16sIII", 0x55AA, VAR_ADDED, 0, attributes, 0, b"\0" * 16, 0,
                           len(encoded), len(value)) + guid.bytes_le
    else:
        head = struct.pack("<HBBIII", 0x55AA, VAR_ADDED, 0, attributes, len(encoded), len(value)) + guid.bytes_le
    assert len(head) == header
    data[offset:offset + total] = head + encoded + value


def delete_variable(data: bytearray, name: str, guid: uuid.UUID = GLOBAL) -> bool:
    """Mark a variable deleted, as the firmware does. Returns whether there was one."""
    found = False
    for old in variables(data):
        if old["valid"] and old["name"] == name and old["guid"] == guid:
            data[old["offset"] + 2] &= VAR_DELETED
            found = True
    return found


def load_option(description: str, part_number: int, part_guid: str, first_lba: int, sectors: int,
                file_path: str = BOOTMGFW) -> bytes:
    """An EFI load option: HD(partition, GPT, GUID)/File(path)."""
    hard_drive = struct.pack("<BBHIQQ", 4, 1, 42, part_number, first_lba, sectors) \
        + uuid.UUID(part_guid).bytes_le + bytes([2, 2])
    name = file_path.encode("utf-16-le") + b"\0\0"
    file_node = struct.pack("<BBH", 4, 4, 4 + len(name)) + name
    path = hard_drive + file_node + struct.pack("<BBH", 0x7F, 0xFF, 4)
    return struct.pack("<IH", 1, len(path)) + description.encode("utf-16-le") + b"\0\0" + path


def add_windows_entry(data: bytearray, part_number: int, part_guid: str, first_lba: int, sectors: int,
                      description: str = "Windows Boot Manager (TUR guest)") -> str:
    """Add the entry and put it first in BootOrder. Returns its number as four hex digits."""
    now = current(data)
    used = {int(n[4:], 16) for n in now if len(n) == 8 and n.startswith("Boot")
            and all(c in "0123456789abcdefABCDEF" for c in n[4:])}
    number = next(n for n in range(0x00D0, 0x0100) if n not in used)
    set_variable(data, f"Boot{number:04X}", load_option(description, part_number, part_guid, first_lba, sectors))
    old = now.get("BootOrder", b"")
    order = [number] + [n for n in struct.unpack(f"<{len(old) // 2}H", old[:len(old) // 2 * 2]) if n != number]
    set_variable(data, "BootOrder", struct.pack(f"<{len(order)}H", *order))
    return f"{number:04X}"


def is_boot_option(name: str) -> bool:
    """`Boot####` (four hexadecimal digits), not BootOrder, BootNext or BootCurrent."""
    return len(name) == 8 and name.startswith("Boot") and all(c in "0123456789abcdefABCDEF" for c in name[4:])


LOAD_OPTION_ACTIVE = 0x1


def parse_load_option(value: bytes) -> dict | None:
    """An EFI_LOAD_OPTION: its attributes, description, device path (as text, and the parts the rule for
    Windows' entry needs) and optional data. None if it is too short to be one."""
    if len(value) < 8:
        return None
    attributes, path_length = struct.unpack_from("<IH", value, 0)
    end = 6
    while end + 1 < len(value) and value[end:end + 2] != b"\0\0":
        end += 2
    raw = value[end + 2:end + 2 + path_length]
    parts, at, hd_guid, hd_gpt, files = [], 0, None, False, []
    while at + 4 <= len(raw):
        kind, sub, length = raw[at], raw[at + 1], struct.unpack_from("<H", raw, at + 2)[0]
        if length < 4 or kind == 0x7F:
            break
        body = raw[at + 4:at + length]
        if kind == 4 and sub == 1 and len(body) >= 38:
            hd_gpt = body[37] == 2                      # signature type 2: a GPT partition GUID
            hd_guid = str(uuid.UUID(bytes_le=body[20:36]))
            parts.append(f"HD({struct.unpack_from('<I', body)[0]},GPT,{hd_guid})")
        elif kind == 4 and sub == 4:
            files.append(body.decode("utf-16-le", "replace").rstrip("\0"))
            parts.append(files[-1])
        else:
            parts.append(f"({kind},{sub})")
        at += length
    return {"attributes": attributes, "active": bool(attributes & LOAD_OPTION_ACTIVE),
            "description": value[6:end].decode("utf-16-le", "replace"), "path": "/".join(parts),
            "hd_guid": hd_guid, "hd_gpt": hd_gpt, "file": files[-1] if files else None,
            "path_is_last": at + 4 <= len(raw) and raw[at] == 0x7F,
            "optional": bytes(value[end + 2 + path_length:])}


def optional_summary(raw: bytes) -> str:
    """Optional data in a few words: its length, the printable text in it (ASCII and UTF-16), its first bytes.
    Windows' own entry is said to carry `WINDOWS` and `BCDOBJECT={9dea862c-...}` there; run 48649937193 kept
    only a hash of the value, so that was never read (report 5.20)."""
    import re
    texts = [m.decode() for m in re.findall(rb"[ -~]{4,}", raw)]
    texts += [m.decode("utf-16-le") for m in re.findall(rb"(?:[ -~]\x00){4,}", raw)]
    return f"{len(raw)} bytes; text: {' | '.join(texts)[:160] or '-'}; starts {raw[:24].hex()}"


def boot_entries(data: bytes) -> dict:
    """BootOrder and each entry's description and target, as text; `optional` only when the entry carries
    optional data, `inactive` only when its active flag is clear (so stand-in entries read as before)."""
    now = current(data)
    entries = {}
    for name, value in sorted(now.items()):
        option = parse_load_option(value) if is_boot_option(name) else None
        if option is None:
            continue
        entry = {"description": option["description"], "path": option["path"]}
        if option["optional"]:
            entry["optional"] = optional_summary(option["optional"])
        if not option["active"]:
            entry["inactive"] = True
        entries[name[4:].upper()] = entry
    raw_order = now.get("BootOrder", b"")
    order = [f"{n:04X}" for n in struct.unpack(f"<{len(raw_order) // 2}H", raw_order[:len(raw_order) // 2 * 2])]
    out = {"boot_order": order, "entries": entries}
    if "BootNext" in now:
        out["boot_next"] = now["BootNext"].hex() if len(now["BootNext"]) != 2 else \
            f"{struct.unpack('<H', now['BootNext'])[0]:04X}"
    return out


# -- arm A of report 5.19: the guest's store as a mirror of the PC's, started through BootNext ------------

AUTHENTICATED = 0x10 | 0x20          # EFI_VARIABLE_AUTHENTICATED_WRITE_ACCESS, _TIME_BASED_AUTHENTICATED_WRITE_ACCESS


def boot_variables(data: bytes) -> dict[str, tuple[int, bytes]]:
    """Every valid global `Boot####` and `BootOrder` of a store: {name: (attributes, value)}. The last valid
    copy of a name wins, as current() reads it."""
    found: dict[str, tuple[int, bytes]] = {}
    for v in variables(data):
        if v["valid"] and v["guid"] == GLOBAL and (is_boot_option(v["name"]) or v["name"] == "BootOrder"):
            found[v["name"]] = (v["attributes"], v["data"])
    return found


def parse_efivarfs(raw: bytes) -> tuple[int, bytes]:
    """One file of Linux's efivarfs (/sys/firmware/efi/efivars/NAME-GUID): four bytes of attributes
    (little-endian), then the value, as efibootmgr reads it."""
    if len(raw) < 4:
        raise VarsError("an efivarfs file has at least four bytes (the attributes)")
    return struct.unpack_from("<I", raw)[0], bytes(raw[4:])


def efivarfs_boot_variables(directory: str = "/sys/firmware/efi/efivars") -> dict[str, tuple[int, bytes]]:
    """A real PC's `Boot####` and `BootOrder` from efivarfs, read only (report 5.19, item 3). TUR writes
    nothing to the PC's firmware: the result only ever goes into a store file of TUR's own. Not used by
    the CI run (its PC is a store file)."""
    import pathlib
    suffix = f"-{GLOBAL}"
    found: dict[str, tuple[int, bytes]] = {}
    for path in sorted(pathlib.Path(directory).glob(f"Boot*{suffix}")):
        name = path.name[:-len(suffix)]
        if is_boot_option(name) or name == "BootOrder":
            found[name] = parse_efivarfs(path.read_bytes())
    return found


def mirror(template: bytes, source: dict[str, tuple[int, bytes]]) -> tuple[bytearray, dict]:
    """A fresh store: `template` with every `Boot####` and `BootOrder` of `source` (from boot_variables or
    efivarfs_boot_variables), same names, same values, same attributes. A `Boot####` of the template that the
    source does not have is marked deleted, so the boot variables equal the source's exactly. Refuses an
    authenticated variable (none of these ever is) and a full store (set_variable)."""
    data = bytearray(template)
    for name, (attributes, _) in sorted(source.items()):
        if attributes & AUTHENTICATED:
            raise VarsError(f"{name} is an authenticated variable (attributes {attributes:#x}); not copied")
    removed = []
    for v in variables(data):
        if v["valid"] and v["guid"] == GLOBAL and (is_boot_option(v["name"]) or v["name"] == "BootOrder") \
                and v["name"] not in source:
            data[v["offset"] + 2] &= VAR_DELETED
            removed.append(v["name"])
    for name in sorted(source, key=lambda n: (n == "BootOrder", n)):      # the entries first, then the order
        attributes, value = source[name]
        set_variable(data, name, value, attributes=attributes)
    if boot_variables(bytes(data)) != source:
        raise VarsError("the mirror does not read back as the source")
    return data, {"copied": sorted(source), "template_entries_removed": sorted(set(removed))}


def set_boot_next(data: bytearray, number: int) -> None:
    """BootNext = `number` (16 bits; non-volatile, boot-service and runtime access, as the other boot
    variables). The firmware deletes it and starts that entry once, at the next start (UEFI 2.10, 3.1.2).
    Refuses a number with no `Boot####` in the store."""
    if not 0 <= int(number) <= 0xFFFF:
        raise VarsError(f"BootNext must be a 16-bit number, not {number!r}")
    if f"Boot{int(number):04X}" not in current(bytes(data)):
        raise VarsError(f"BootNext would name Boot{int(number):04X}, which this store does not have")
    set_variable(data, "BootNext", struct.pack("<H", int(number)))


def boot_next(data: bytes) -> int | None:
    value = current(data).get("BootNext")
    return struct.unpack("<H", value)[0] if value is not None and len(value) == 2 else None


def windows_entry(data: bytes, exclude: tuple | list | set = (), esp_guid: str | None = None) -> dict:
    """Windows' own entry, by this rule (report 5.19, 5.20): the FIRST in BootOrder whose device path is a GPT
    partition (the EFI system partition when `esp_guid` is given) followed by exactly
    \\EFI\\Microsoft\\Boot\\bootmgfw.efi (letter case ignored), that is not one of `exclude` (TUR's own entry,
    which in these runs points at the same file). Optional data is NOT required to carry a marker: the runs so
    far never read it. With duplicates (5.18: 0003 and 0001), the first in BootOrder. Raises VarsError, with
    what it saw, when no entry qualifies."""
    now = current(data)
    raw = now.get("BootOrder", b"")
    order = list(struct.unpack(f"<{len(raw) // 2}H", raw[:len(raw) // 2 * 2]))
    skip = {int(str(n), 16) if not isinstance(n, int) else n for n in exclude}
    seen = []
    for number in order:
        value = now.get(f"Boot{number:04X}")
        option = parse_load_option(value) if value is not None else None
        if option is None:
            seen.append(f"{number:04X}: missing")
            continue
        qualifies = (option["hd_guid"] is not None and option["hd_gpt"] and option["path_is_last"]
                     and (option["file"] or "").lower() == BOOTMGFW.lower()
                     and option["path"].count("/") == 1
                     and (esp_guid is None or option["hd_guid"] == str(uuid.UUID(esp_guid))))
        if qualifies and number not in skip:
            return {"number": f"{number:04X}", "position": order.index(number), "description": option["description"],
                    "path": option["path"], "active": option["active"],
                    "optional": optional_summary(option["optional"]) if option["optional"] else None,
                    "rule": "first in BootOrder: HD(GPT) on the EFI system partition, then \\EFI\\Microsoft\\Boot\\"
                            "bootmgfw.efi, not TUR's own entry"}
        seen.append(f"{number:04X}: {option['description']!r} {option['path']}"
                    + (" (excluded: TUR's own)" if qualifies else ""))
    others = sorted(n[4:] for n in now if is_boot_option(n) and int(n[4:], 16) not in order)
    raise VarsError("no Windows entry in BootOrder (" + ("; ".join(seen) or "BootOrder is empty or absent")
                    + (f"; entries outside BootOrder: {', '.join(others)}" if others else "") + ")")


def guest_mirror(template: bytes, source: dict[str, tuple[int, bytes]], exclude=(), esp_guid: str | None = None,
                 boot_next_number: int | None = None) -> tuple[bytearray, dict]:
    """The guest's store of arm A: mirror(template, source), then BootNext = Windows' entry (windows_entry,
    or `boot_next_number` when given). Raises VarsError when there is no Windows entry or the store is full."""
    data, record = mirror(template, source)
    if boot_next_number is None:
        chosen = windows_entry(bytes(data), exclude=exclude, esp_guid=esp_guid)
        boot_next_number = int(chosen["number"], 16)
        record["windows_entry"] = chosen
    set_boot_next(data, boot_next_number)
    if boot_next(bytes(data)) != boot_next_number:
        raise VarsError("BootNext does not read back as written")
    record["boot_next"] = f"{boot_next_number:04X}"
    record["excluded"] = sorted(f"{int(str(n), 16) if not isinstance(n, int) else n:04X}" for n in exclude)
    return data, record


def diff(before: bytes, after: bytes) -> dict:
    """What changed between two stores (valid global variables by name): added, removed, changed, whether
    BootNext is gone, and both stores' boot entries decoded when they differ."""
    a, b = current(before), current(after)
    out = {"added": sorted(set(b) - set(a)), "removed": sorted(set(a) - set(b)),
           "changed": sorted(k for k in a if k in b and a[k] != b[k]),
           "boot_next_before": boot_next(before), "boot_next_after": boot_next(after)}
    out["boot_next_gone"] = out["boot_next_before"] is not None and "BootNext" not in b
    for key in ("boot_next_before", "boot_next_after"):
        if out[key] is not None:
            out[key] = f"{out[key]:04X}"
    ea, eb = boot_entries(before), boot_entries(after)
    ea.pop("boot_next", None)
    eb.pop("boot_next", None)
    if ea != eb:
        out["boot_before"], out["boot_after"] = ea, eb
    return out
