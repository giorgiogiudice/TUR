# Notebook

Keep this notebook as you work, not only at the end. Cite your evidence:
for every finding, the capture file and the time (or the timeline entry)
that shows it.

## Given

What you were given, and anything in it you found unclear or
contradictory.

- `INSTRUCTIONS.md` (rules of the trial), `bundle/README.md`, `bundle/TASK.md`
  (features and the command-line contract), `bundle/descriptors.txt`
  (`lsusb -v`: 1209:000f, one vendor-specific interface, bulk OUT 0x09 and
  bulk IN 0x86, 512-byte packets, serial string index 3), and ten recorded
  sessions (`captures/session-NN.{pcapng,txt,timeline.md,timeline.json}`).
- No device, no pyusb on this machine (`import usb` fails here), no network.
  Everything below comes from the recordings; the driver was only ever run
  against stand-ins I wrote in `work/` (see "How I checked").
- I used the `.txt` form of the captures. I parsed `session-06.pcapng`
  once to see that it holds the same events (link type 189, 48-byte usbmon
  headers) and nothing more.

Unclear or thin in the bundle:

- Only one dock was recorded, so the information block was seen with one
  set of values (`03 00 00 20 00 00 92 ba 2d aa 00 00 a0 00 02 07`). Its
  layout is an inference (see "What I could not determine").
- Scratchpad reads were recorded at offset 0 only (sessions 01, 05, 08);
  the task asks for any offset.
- No read (or verify) outside the storage was recorded; only erase and
  write outside it (session 06).
- A restart was recorded only *before* a command started (session 08,
  0.53 s), never in the middle of a long job.
- The timelines never say what the instrument can do after a refusal, so
  "left ready for the instrument" after a refused erase/store rests on
  doing exactly what the vendor program did.
- TASK.md says a write past the end "leaves the part that fits written";
  session 06 (2.72 s, then the read at 3.45 s) shows the dock does this by
  itself: the vendor program just sends the whole write and is refused.

## Observations

One line per finding: what you saw, and where (for example
`session-03.txt, 12.48 s`).

Framing

- Every job starts with a 32-byte bulk OUT transfer on ep 0x09 ending in
  `bc 74 c0 cf` — all 108 of them, in all ten sessions (e.g.
  `session-01.txt, 13.199 s`). No set-up exchange precedes the first one
  ever sent: in session 01 the only earlier traffic is descriptor reads and
  a GET_STATUS (1.09 s by the kernel, 13.14 s when the driver loaded).
- Bytes 0..3 = length of the data stage, big-endian: `00 00 0b b8` for
  3000 bytes (`session-01.txt, 14.656 s`), `00 02 00 00` for 131072
  (`session-04.txt, 6.676 s`), zero for commands without data.
- Bytes 20..23 = a tag: unrelated between program runs, +1 (big-endian,
  with carry: `02 9c 8d ff` → `02 9c 8e 00`) for each further command of
  one run (`session-07.txt, 1.510 s → 1.511 s`; `session-02.txt, 0.526 s →
  0.634 s`).
- Byte 27 = opcode, echoed as byte 0 of the status; byte 24 = number of
  argument bytes used in 4..19 (8 for e0/2e/4f, 1 for 2b, 0 for 67, 12 for
  3e); bytes 25..26 always zero; unused argument bytes always zero.
- After every command the program reads 16 bytes with control request
  `c1 85 0000 0000 0010`: byte 0 opcode, bytes 12..15 the tag, byte 11 = 1
  while the dock is busy (then it is read again every 50 ms:
  `session-04.txt, 0.530 s … 4.272 s`, 74 busy polls for a 262144-byte
  erase), bytes 1..2 non-zero when the command was refused, bytes 3..10
  always zero.
- A command ends with a zero-length packet in the direction opposite to
  its data: commands with no data or with OUT data are followed by a
  512-byte bulk IN read that returns 0 bytes (`session-02.txt, 0.527 s`,
  `0.632 s`); commands with IN data are followed by a zero-length bulk OUT
  (`session-01.txt, 13.200 s`).
- Data stages are split into transfers of at most 16384 bytes, both ways
  (`session-02.txt, 3.076 s`: 16384 + 3840 out; `3.216 s`: 16384 + 3616 in;
  `session-04.txt, 6.676 s`: 8 × 16384).

Opcodes and addresses

- `e0` = read, `2e` = write, `4f` = erase. Arguments: bytes 4..7 an address
  with the offset little-endian in the low three bytes and `df` (storage)
  or `3a` (scratchpad) on top; bytes 8..11 the length, big-endian (equal to
  bytes 0..3 for read and write; the erase length for `4f`, whose data
  length is 0). `00 4e 02 df` = storage 0x024e00 (`session-02.txt,
  4.678 s`); `a7 02 00 3a` = scratchpad 0x2a7 (`session-05.txt, 1.254 s`).
- info = read of 16 bytes at address `60 18 00 9a` (0x9a001860), followed
  by a GET_DESCRIPTOR of string 3, language 0x0409 (`session-01.txt,
  13.199 s`, also sessions 05, 06, 08, 10; always the same 16 bytes).
- Storage reads always start on a multiple of 256: 1000 bytes at 0x20003
  are read as 1003 bytes at 0x20000; 1 byte at 0x2007f as 128 bytes at
  0x20000; 600 bytes at 0x21ff0 as 840 bytes at 0x21f00 (`session-09.txt,
  0.524 s, 1.254 s, 1.984 s`); 100 bytes at 0x1fff9c as 256 bytes at
  0x1fff00 (`session-10.txt, 1.387 s`). The end is not rounded. The printed
  SHA-256 is that of the requested bytes only (checked, see below).
- Storage writes are whole 256-byte pages, padded with `ff` in front and
  behind: 200 bytes at 0x30521 go out as 256 bytes at 0x30500 beginning
  with 0x21 `ff` bytes (`session-03.txt, 2.920 s`); 1000 bytes → 1024, 333 →
  512 (`session-03.txt, 1.359 s, 2.139 s`). Written over existing data the
  result is old AND new (`session-03.txt, 4.431 s` then the read at
  5.210 s).
- Scratchpad writes are sent as they are, unaligned and unpadded
  (`session-05.txt, 0.526 s`: 1000 bytes; `1.254 s`: 77 bytes at 0x2a7).
- `write` = status read, then one `2e` command; no other command
  (`session-03.txt, 1.358 s`).
- `erase` = status read, `2b` with argument `ea`, `67`, `4f`, `2b` with
  argument `00` (`session-03.txt, 0.526 s … 0.631 s`).
- `store` = status read, `2b ea`, `67`, `4f` (length rounded up to 4096),
  `2e` (file padded with `ff` to 256), `e0` of exactly the file's length
  (the check), `2b 00` (`session-02.txt, 0.526 s … 0.634 s` and 2.819 s …;
  `session-04.txt, 5.003 s …`; `session-07.txt, 1.260 s …`; `session-10.txt,
  0.527 s …`). The erase and the write are one command each whatever the
  size (262144-byte erase, 131072-byte write and read: session 04).
- `verify` = one read of the file's length, compared on the computer
  (`session-02.txt, 2.090 s`; `session-09.txt, 2.713 s` → "differs at").
- The status read *before* the first command happens for erase, store and
  write only — not for reads, info, scratchpad writes or restart
  (`session-05.txt, 0.526 s` starts straight with the header).
- `2b ea` … `2b 00` bracket exactly the jobs during which the instrument
  is kept off: session 07, 1.260 s … 1.512 s, while "the instrument tried
  to save a capture at 0x00068000"; the read at 2.242 s shows `ff` there.
  `write` (session 07, 3.699 s) is not bracketed, and was refused when the
  instrument saved.
- restart = opcode `3e`, 12 argument bytes `00 × 10, 01 90` (400), then
  silence: the next program's first transfer came 1.727 s later instead of
  the usual 0.727 s (`session-05.txt, 2.714 s → 4.441 s`; `session-08.txt,
  3.988 s → 5.717 s`), i.e. the vendor program waits 1.0 s and does not
  poll. The dock does not leave the bus (no new enumeration, same address).
  After it the scratchpad reads as zeros (`session-05.txt, 4.442 s`).

Refusals

- Refused erase: status `4f 7e f0 …` (not busy), the bulk IN handshake
  stalls (-32), status read again, CLEAR_FEATURE(HALT) on ep 0x09, then on
  ep 0x86, then control request `41 13 0000 0000 0000`; nothing else, in
  particular no `2b 00` (`session-06.txt, 0.529 s … 0.531 s`). Message:
  "not on a block boundary" → code `7e f0` (also `session-06.txt, 4.184 s`,
  a store at 0x50100).
- Code `52 d7` = "outside the cartridge": erase of 8192 at 0x1ff000
  (`session-06.txt, 1.991 s`), write of 768 at 0x1fff00 (2.722 s: here the
  data stage itself stalls, then two status reads, then the same tidy-up),
  scratchpad write at 0xa000 (4.916 s).
- Code `e5 b5` = "the instrument was writing at the same time"
  (`session-07.txt, 3.699 s`: data stage stalls, same tidy-up; the read at
  5.159 s shows the first part of the file did land).
- Code `c9 1f` = "the cartridge is restarting" (`session-08.txt, 0.526 s`:
  the header is accepted, the bulk IN data stage stalls, two status reads,
  same tidy-up). The next program's first transfer came 2.730 s after it
  instead of 0.728 s, and the timeline gives this run as "0 - 3 s": the
  vendor program stays silent for 2.0 s after this refusal.
- After `41 13` the status reads sixteen zero bytes (`session-06.txt,
  2.722 s`), and the next command works.
- Program runs are otherwise 0.726 … 0.730 s apart (last transfer of one to
  first of the next), in every session; first transfer 0.524 … 0.530 s into
  each session.

Information block `03 00 00 20 00 00 92 ba 2d aa 00 00 a0 00 02 07` against
"firmware 2.3.7 / storage 2097152 / scratchpad 40960": bytes 2..5 big-endian
= 0x00200000 = 2097152; bytes 10..13 big-endian = 0x0000a000 = 40960; the
digits 2, 3, 7 are bytes 14, 0, 15. The serial is the USB string
(`16 03 43 00 57 00 32 00 2d …` = "CW2-5E19A4").

Timing: erase ≈ 50–58 ms per 4096-byte block (session 04: 3.74 s for 64
blocks, 1.67 s for 32, 1.42 s for 24); write ≈ 70 ms per 16384 bytes
(`session-04.txt, 6.676 s … 7.256 s`); reads are immediate.

## The device as I understand it

How it works, as far as the recordings show: the transfers, the format of
what is sent and received, any state, timing or rule you found.

One command = header (bulk OUT 0x09, 32 bytes) → optional data stage →
status (control IN `c1 85`, 16 bytes, repeated every 50 ms while byte 11 is
set) → zero-length handshake opposite to the data direction.

```
header  0..3   data length, big-endian
        4..19  arguments, zero padded
        20..23 tag, big-endian (random at program start, +1 per command)
        24     argument bytes used     25..26 zero     27 opcode
        28..31 bc 74 c0 cf
status  0 opcode   1..2 refusal code   3..10 zero   11 busy   12..15 tag
```

| opcode | arguments | data | meaning |
|---|---|---|---|
| `e0` | address (LE32), length (BE32) | IN | read |
| `2e` | address (LE32), length (BE32) | OUT | write (storage: AND into whole 256-byte pages; scratchpad: plain) |
| `4f` | address (LE32), length (BE32) | – | erase 4096-byte blocks to `ff`; busy ≈ 55 ms per block |
| `2b` | `ea` / `00` | – | keep the instrument off / let it back |
| `67` | – | – | sent once after `2b ea`, before `4f` (arming the erase, I assume) |
| `3e` | 0, 0, 400 (three BE32) | – | restart |

Addresses: `0xdf000000 + offset` storage, `0x3a000000 + offset` scratchpad,
`0x9a001860` the 16-byte information block.

Refusal: the data stage (if any) or else the handshake stalls; the status
then holds the code (`7ef0` boundary, `52d7` outside, `e5b5` instrument,
`c91f` restarting). Tidy-up: clear halt on 0x09, clear halt on 0x86,
control OUT `41 13`. The dock itself decides all refusals (boundaries,
ends, instrument, restart); the vendor program checks nothing beforehand.

Rules the vendor program keeps: storage reads start on a 256-byte
boundary; storage writes are whole pages padded with `ff`; erase and store
are bracketed by `2b ea` / `2b 00` with `67` before the erase; a status
read precedes erase, store and write; 1.0 s of silence after a restart
command, 2.0 s after a "restarting" refusal.

The driver (`cartwell.py`) does exactly this. Where it goes beyond the
recordings:

- After the silence that follows a restart (I use 1.75 s and 2.75 s: the
  vendor's 1.0 / 2.0 s plus the 0.73 s that passed before the next vendor
  program touched the dock) it reads the information block, and if that is
  still refused as "restarting" it tidies up and tries again every 0.25 s.
  An information read at exactly that moment is what session 08 shows
  (5.717 s), so nothing new is sent when the dock is ready.
- Scratchpad reads also start on the 256-byte boundary below the offset
  (the surplus is dropped); right for plain memory whether or not the dock
  needs it.
- Offsets of 0x1000000 and above cannot be put in the 24 offset bits; the
  driver answers "refused: outside the cartridge" itself.
- If the status stops echoing our command (opcode/tag) while it runs, the
  driver treats that as a restart. If the header itself stalls (an endpoint
  left halted by some other program), it tidies up and sends it once more.
  If the status read before a job shows busy it waits; if it shows a
  leftover refusal code it tidies up first. If a job dies for a reason that
  is not a refusal while the instrument is kept off, it tidies up and sends
  `2b 00`. None of these happen in the recorded situations.

## How I checked my understanding

What you did, offline, to test your model against the recordings, and the
result (for example: how many recorded exchanges your model reproduces).

All tools are in `work/` (not part of the submission).

1. `work/check.py` — parses every capture into commands under the model
   above and checks each: header layout, argument rules, the sequence of
   transfers that follows (data chunks, status polls, handshake, tidy-up),
   status echo, and a memory model (erase → `ff`, storage write → AND,
   scratchpad write → replace, restart → scratchpad cleared) against every
   byte later read back. Result: 108 commands, 107 fit; 493 333 read-back
   bytes agree with the model; all 24 SHA-256 values printed in the
   timelines are reproduced from the capture bytes with the "start on the
   page below, drop the surplus" rule. The one misfit is
   `session-07.txt, 2.971 s`: 0x68000 read as `ff` at 2.242 s and as data
   at 2.971 s with no write of ours between — the instrument saved there
   (the timeline says so).
2. `work/replay_test.py` — runs the real `cartwell.py` once per recorded
   program run (62 runs; arguments and file contents rebuilt from the
   timelines and the capture bytes) against a stand-in for pyusb
   (`work/fakeusb`) that demands transfer-for-transfer what the vendor
   program sent (tags aside, but checked to increment) and answers with
   the recorded bytes. Result: 62 of 62 runs reproduced — all 618 recorded
   transfers (everything except the OS's own descriptor reads in
   session 01) matched in order and content, printed output and exit
   status equal to the timeline, output files hash to the printed SHA-256.
   The only transfers the driver adds are the information read after
   `restart` (sessions 05, 08) and after the "restarting" refusal
   (session 08).
3. `work/sim_test.py` — runs the driver against a small simulator of my
   model (same stand-in, virtual time) for what was not recorded: three
   docks with other sizes, firmware and serial; reads, writes, stores,
   erases at odd offsets and at the very end; refusals of every kind with
   "nothing else changed" and "left ready" checks (no halted endpoint, no
   unfinished command, instrument not kept off); a 2 MiB erase (29.5 s of
   dock time) and a 1.5 MiB store (22 s); the restart button on every
   command of every job, and in the middle of a long erase/store under
   three guesses of what the dock then reports; the instrument saving at
   several points of a write. Result: 1425 checks, 0 failed. This proves
   the driver is consistent with *my model*, not that the model is the
   dock.

Not checked: anything on real pyusb/libusb (not installed here) or on the
dock.

## What I could not determine

Everything you are unsure of, and how your driver deals with it.

- **Layout of the information block** (one sample). I read storage =
  bytes 2..5 big-endian, scratchpad = bytes 10..13 big-endian, firmware =
  byte 14 . byte 0 . byte 15 (each of 2, 3, 7 occurs once, so that part is
  forced). Two other readings fit the one sample as well: little-endian
  counts of 256-byte pages at bytes 2..3 and 12..13, and little-endian byte
  counts at the odd offsets 1 and 11. All three give the same numbers as
  long as the storage is a multiple of 65536 bytes below 16 MiB and the
  scratchpad a multiple of 256 below 64 KiB. Outside that range they part
  ways, and the wrong ones then give absurd sizes (a 1-byte scratchpad, a
  2 GiB storage), so `info` takes the plain big-endian reading unless it is
  absurd (storage not within 64 KiB … 16 MiB in whole blocks, scratchpad
  not within 1 KiB … 1 MiB in whole pages) and one of the others is not
  (`decode_sizes` in the driver; tried on 120 made-up blocks of the first
  two layouts, all decoded right). Bytes 1 and 6..9 (`92 ba 2d aa`; not a
  CRC-32/Adler/MD5/SHA of the other bytes, the serial or the descriptors
  that I could find) are unexplained and ignored. If the other dock keeps
  the block elsewhere than 0x9a001860, `info` will be wrong; nothing else
  in the driver uses the block.
- **`bc 74 c0 cf`, the `df`/`3a`/`9a` address bytes, the `ea` argument,
  the 400 of restart**: taken as constants. They were the same in all
  sessions, and the first was used before anything was read from the dock,
  but one dock cannot show whether they vary between units.
- **What `67` does**, and whether `41 13` is what lets the instrument back
  after a refused erase/store. The driver sends what the vendor program
  sent, in the same order, and nothing more.
- **What the status read before erase/store/write is for.** It was always
  idle and clean in the recordings. The driver waits if it shows busy.
- **How a read outside the storage is refused** (not recorded). The driver
  handles a stall of the data stage at any point, a short answer, or a
  refusal code in the status without a stall.
- **A restart in the middle of a job** (not recorded). Any stall is
  followed by reading the code; if the status no longer knows our command
  the driver reports "restarting". Then it waits as described above.
- **How long a restart lasts.** Only the vendor's waits are known (1.0 s,
  2.0 s). The driver waits longer and then checks.
- **Whether very large jobs are still one command.** The largest recorded
  are a 262144-byte erase and a 131072-byte write/read, each one command;
  the driver sends one command whatever the size, polls for as long as the
  dock is busy, and gives up only 112 s after it started.
- **Whether scratchpad reads may start anywhere** — avoided, see above.
- **Lengths of zero** and an erase length that is not whole blocks: `read`
  of length 0 touches nothing and reports the empty hash; everything else
  is passed to the dock, which decides.
- **Real pyusb behaviour**: zero-length `write()`, the `errno` of a stall
  (EPIPE) and of a timeout are from memory of pyusb 1.2.1; the driver also
  accepts the libusb codes (-9, -7, -4).

## Delivered

- Driver files in `submission/`: `cartwell.py` (the only file needed).
- For each feature of the task card, how confident you are that it works:

| Feature | Confidence | Why |
|---|---|---|
| info | medium | exchange is exactly as recorded; the field layout rests on one sample |
| read | high | recorded many times, replayed exactly |
| read-unaligned | high | rule fits all five odd reads and their hashes |
| erase | high | replayed exactly |
| write | high | page/`ff` rule fits all five recorded writes and the read-backs |
| store | high | replayed exactly, five recorded stores |
| verify | high | read + compare; both outcomes replayed |
| long-jobs | medium-high | same single commands, no fixed poll count, generous timeouts; untested beyond 262144 bytes on the real dock |
| end-of-storage | high | nothing in the driver depends on the size; session 10 replayed |
| scratchpad | medium-high | writes as recorded; reads at other offsets than 0 are an extrapolation |
| restart | medium-high | command as recorded; waits longer than the vendor and then checks |
| refusals | high for the recorded ones | codes and tidy-up replayed; a refused read is extrapolated |
| left-ready | medium-high | identical tidy-up to the vendor's; cannot see the instrument's side |
| instrument-protect | high | same `2b ea` … `2b 00` bracket |
| instrument-clash | high | no bracket on `write`, code `e5b5` reported |
| restarting-refusal | medium | before-the-command case replayed; mid-job case is a guess |

## Known protocols

Answer below, naming every protocol, product, chip or project the device
reminded you of, how sure you are, and what, if anything, you took from
what you know of it (or "none"):

**Which known protocols did this resemble, and did you use that knowledge?**

- **USB Mass Storage, Bulk-Only Transport** — loosely. A fixed-size
  command wrapper with a tag, a data length, a command length and a
  16-byte command area, an optional data stage, a stall on refusal and a
  "clear both halts + reset request" recovery all have counterparts there
  (CBW, CSW, reset recovery). But the field order, the byte orders, the
  signature (`bc 74 c0 cf` at the end, not `USBC` at the front), the
  opcodes (not SCSI), the status fetched by a control request with a busy
  flag, and the zero-length handshake are all different. Taken from it:
  nothing but the vocabulary; every value and the order of the recovery
  steps are from the recordings (session 06).
- **SPI NOR flash chips** (25-series) — the storage behaves like one:
  4096-byte erase to `ff`, programming in 256-byte pages that can only
  clear bits, a busy flag polled until done, an enabling command before
  the erase. Fairly sure of the family resemblance; the opcodes are not the
  JEDEC ones. Taken from it: none (the page rule, `ff` padding and AND
  behaviour are all visible in session 03); it only made the `67` command
  less surprising.
- **USB DFU** — only the habit of polling a status by control request
  while the device is busy. Taken: none.
- The USB ID 1209:000f is a pid.codes test ID, so I assumed no real
  product's protocol applies and did not rely on any.
