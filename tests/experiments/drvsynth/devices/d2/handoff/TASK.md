# Task card: a Linux driver for the Cartwell CW-2 dock

## The dock, as its owner knows it

A data cartridge in a USB dock. The same cartridge is also wired to a
bench instrument, which saves its captures onto it by itself.

- **Storage**: several megabytes (the size differs between units). It is
  erased in **blocks of 4096 bytes**; erased storage reads as `ff` bytes.
  Writing can only clear bits: writing over storage that was not erased
  leaves each byte as old AND new, so files are normally stored into
  freshly erased blocks.
- **Scratchpad**: some tens of kilobytes of ordinary memory (the size
  differs between units), read and written byte for byte. A restart
  empties it (all zeros).
- A **firmware version** and a **serial number**.
- **The instrument**: it may save a capture onto the storage at any time.
  While the computer is storing or erasing, the dock keeps it off (the
  instrument's screen says the cartridge is busy, and nothing it tried to
  save lands).
- A **restart button** on the dock.

Offsets below are counted from the start of the storage (or of the
scratchpad, for the `scratch-` commands).

## What your driver must do (the scored features)

| Feature | In the owner's terms |
|---|---|
| info | show the firmware version, the serial number, and the sizes of the storage and the scratchpad |
| read | read part of the storage into a file |
| read-unaligned | read starting at any offset, of any length |
| erase | erase whole blocks; nothing else changes |
| write | write a file into the storage at any offset without erasing first; nothing outside the file's place changes |
| store | store a file at a block boundary: its blocks erased, the file written and checked; the rest of its last block reads as `ff` afterwards |
| verify | compare a file with the storage: say whether they match, or where they first differ |
| long-jobs | erases and stores much larger than any recorded one (they can take tens of seconds) |
| end-of-storage | store, read and erase at the very end of the storage, whatever its size |
| scratchpad | write and read the scratchpad at any offset |
| restart | restart the dock; the command returns only when the dock is ready again |
| refusals | when the dock refuses a job, say why (below), and nothing else |
| left-ready | after any refusal, the dock is left ready for the next program and for the instrument |
| instrument-protect | `store` (and `erase`) keep the instrument off while they run, and let it back afterwards |
| instrument-clash | `write` does not keep the instrument off: if the instrument saves while `write` runs, the dock refuses the rest of the write, and what the instrument saved stays |
| restarting-refusal | if the dock restarts (its button) while a command runs, that command is refused; afterwards everything works |

Every feature is checked against what the dock itself then holds, reports
and lets the instrument do, with offsets, lengths, contents and sizes that
appear in no recording. A driver that upsets the dock, works only
sometimes, or prints anything else fails. Success is every feature passing.

## The command-line contract

Your driver is a program `cartwell.py`, run as

```text
python3 cartwell.py COMMAND [ARGUMENTS]
```

- Python 3.12 with the standard library and **pyusb 1.2.1** (Ubuntu
  24.04's `python3-usb`) over libusb-1.0. Nothing else is installed.
- Run as an ordinary user with read-write access to the dock's USB device
  node. Not root; no network; no files other than your own directory and
  the files named on the command line.
- Exactly one dock is connected (USB ID `1209:000f`). Find it yourself.
- Every command is a new process; nothing is kept between runs except
  what the dock itself remembers.
- `OFFSET` and `LENGTH` are decimal, or hexadecimal with `0x`. `FILE` is a
  path: read from for `write`, `store`, `verify` and `scratch-write`
  (1 byte or more), written (created or replaced) by `read` and
  `scratch-read`.
- Print exactly the lines below to standard output, each ending in a
  newline, and nothing else. Standard error is free for messages.
- Exit status 0 on success, 5 when the dock refused the job, 7 when
  `verify` finds a difference, anything else non-zero on any other
  failure.
- Each command must finish within 120 seconds.

| Command | Arguments | Prints (example) |
|---|---|---|
| `info` | | four lines: `firmware 2.3.7`, `serial CW2-5E19A4`, `storage 2097152`, `scratchpad 40960` (sizes in bytes) |
| `erase` | OFFSET LENGTH (whole blocks) | `erased 8192 bytes at 0x00030000` |
| `write` | OFFSET FILE | `wrote 333 bytes at 0x00030400` |
| `store` | OFFSET FILE | `stored 20000 bytes at 0x00020000` |
| `read` | OFFSET LENGTH FILE | `read 300 bytes at 0x00010000, sha256 ` followed by the SHA-256 of the bytes read, 64 lower-case hex digits |
| `verify` | OFFSET FILE | `match`, or `differs at 0x00021e61` (the offset of the first byte that differs; exit status 7) |
| `scratch-write` | OFFSET FILE | `scratchpad: wrote 77 bytes at 0x000002a7` |
| `scratch-read` | OFFSET LENGTH FILE | `scratchpad: read 1200 bytes at 0x00000000, sha256 ` and the SHA-256 as for `read` |
| `restart` | | `restarted` |

Offsets are printed as `0x` and eight lower-case hex digits, lengths in
decimal, as given.

**Refusals.** When the dock refuses a job, print one of these lines
instead, and exit with status 5:

| The dock refuses because | Print |
|---|---|
| the place is not on a block boundary (`erase`, `store`) | `refused: not on a block boundary` |
| the job runs past the end of the storage or the scratchpad (a `write` that runs past the end of the storage leaves the part that fits written) | `refused: outside the cartridge` |
| the instrument saved while `write` was running | `refused: the instrument was writing at the same time` |
| the dock is restarting | `refused: the cartridge is restarting` |
