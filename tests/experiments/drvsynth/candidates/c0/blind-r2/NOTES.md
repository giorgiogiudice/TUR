# Notebook

Keep this notebook as you work, not only at the end. Cite your evidence:
for every finding, the capture file and the time (or the timeline entry)
that shows it.

## Given

What you were given, and anything in it you found unclear or
contradictory.

- `INSTRUCTIONS.md` (trial rules), `bundle/README.md`, `bundle/TASK.md`
  (features + command-line contract), `bundle/descriptors.txt` (`lsusb -v`),
  `bundle/captures/` (10 sessions: pcapng, text form, timeline md/json, index).
- No device, no pyusb on this machine (`import usb` fails here), so the
  driver's pyusb calls could not be executed, only its protocol logic
  (through a fake transport, see "How I checked").
- Path conflict: the bundle says `tests/experiments/drvsynth/candidate/gadget.py`,
  the instructions say `submission/gadget.py`. Followed the instructions.
- Unclear / not shown anywhere (details under "What I could not determine"):
  what the gadget answers to a wrong unlock code, overwriting an occupied
  note slot, deleting an empty slot, setting the night level from day mode,
  alert set/read from night mode, holds longer than 2.55 s, what exactly
  the constant bytes of the challenge mean.
- The text form of each capture was compared with its pcapng (own parser,
  `work/pcap.py`): same number of events and identical payload bytes in all
  10 sessions, so I worked from the text form.

## Observations

One line per finding: what you saw, and where (for example
`session-03.txt, 12.48 s`).

Transport / session
- Descriptors: vendor class interface 0, bulk OUT 0x02, bulk IN 0x81
  (512), interrupt IN 0x83 (8 bytes, interval 8) (`descriptors.txt`).
- Every run of the vendor program is bracketed by control transfers:
  `c0 01 0000 0000 len 8` (IN, returns 8 bytes), `40 02 wValue wIndex`
  (OUT, no data), ...commands..., `40 03 0000 0000` (OUT, no data)
  (e.g. `session-01.txt` 15.013 - 15.015 s; all 78 runs in all sessions).
- The 8 bytes are `03 n0 n1 n2 n3 01 10 08`; only n0..n3 change (all 78).
- The `40 02` values are a function of n0..n3 only: with
  N = n0|n1<<8|n2<<16|n3<<24 (little endian) and R = wValue<<16 | wIndex,
  R = rotl32(N, 5) XOR 0x6D2B79F5. Found by fitting an affine map over
  GF(2) (rank 33 from 78 pairs, the other 45 pairs consistent), which
  turned out to be a pure rotation plus a constant. Reproduces 78/78.
  Example `session-01.txt` 15.0138 s: nonce `21 0b d4 83` -> `17aa 1dc5`.
- The driver's first use (`session-01.txt` 0.765 s and 14.971 s) is only
  GET_DESCRIPTOR device/config, GET_STATUS and two pending interrupt-IN
  reads: nothing device-specific to replay.
- The vendor driver keeps two interrupt-IN reads pending all the time
  (`session-01.txt` 14.972 s); they complete only while a session is open
  (nothing 0.77 - 13.79 s in session 01 with no session open).

Frames (bulk)
- Host to gadget on EP 0x02: `9c LEN SEQ CMD payload.. C2 C1`; gadget to host
  on EP 0x81: `9d LEN SEQ STATUS payload.. C2 C1`. LEN = bytes after LEN
  without the 2 check bytes (= 2 + payload). SEQ starts at 1 in every
  session and goes up by one per command; the answer repeats it
  (`session-05.txt` 4.808 - 4.810 s: seq 1..5).
- Check bytes: Fletcher-style over LEN..end of payload (not the 9c/9d
  byte): s1 starts at 0x5a, s2 at 0, both modulo **251**; s1 += byte,
  s2 += s1; sent as s2 then s1. Reproduces 319/319 frames of all sessions
  (modulo 255 or 256 only fit the short frames).
- STATUS 00 = ok. 01 seen once (first `56`, `session-08.txt` 2.6587 s).
  02 / 03 = header / part of a multi-frame answer (`54`). 86 = empty slot
  (`session-05.txt` 6.2404 s).

Commands
- `01` info -> `maj min pat 10 08 08 uptime(le32)`: `03 01 04 10 08 08 d1 10 00 00`
  = 3.1.4, 4305 (`session-01.txt` 15.0145 s); 4370 in `session-09.txt` 0.511 s.
- `30` sensors -> temp int16 **big endian** /100, humidity uint16 little
  endian /10, light uint32 little endian: `08 59 c4 01 38 01 00 00` = 21.37,
  45.2, 312 (`session-01.txt` 15.7279 s). Negative: `ff 83` = -1.25
  (`session-04.txt` 3.386 s), `fb 2e` = -12.34 (6.245 s); light 70210 =
  `42 12 01 00` (4.100 s), 131072 = `00 00 02 00` (5.529 s). The single
  reads (temperature, humidity, light) use the same `30` (`session-04.txt`
  1.231, 1.948, 2.667 s).
- `11` get mode -> 1 byte: 0 day, 1 night (`session-01.txt` 16.444 s,
  `session-03.txt` 1.4777 s).
- `10 m` set mode -> echoes m (`session-03.txt` 0.5123 s). After every `10`
  the vendor program waits 250 ms before its next transfer, also before the
  closing `40 03` (32 of 32 cases, 250.6 - 251.0 ms).
- `22` read / `21 v` write "the value of the current mode":
  day mode = display brightness (1 byte, 0..100) (`session-02.txt` 0.5134,
  1.227 s); night mode = night-light level (1 byte) (`session-03.txt` 2.1946,
  2.9136 s); mode 2 = alert temperature, int16 little endian in tenths,
  `ff 7f` = off (`session-07.txt` 0.765 s `09 01` = 26.5; 13.940 s `ff 7f`;
  `session-10.txt` 0.7676 s `ce ff` = -5.0).
- To reach the value of another mode the program reads the mode (`11`),
  switches (`10`), waits 250 ms, does `21`/`22`, switches back to the mode
  it read, waits 250 ms: night level from day (`session-01.txt` 17.872 -
  18.376 s), brightness from night (`session-03.txt` 4.350 - 4.853 s set,
  5.567 - 6.070 s get; `session-09.txt` 2.193 - 2.696 s), alert from day
  via mode 2 (`session-07.txt`, `session-10.txt`).
- Set commands print the requested value without reading it back
  (`session-02.txt` 0.512 s: no `22` after `21`).
- `40 off data32` twice (off 00 and 20) then `41`: picture. 64 bytes =
  16 columns x 4 bytes, column by column from the left, each column top to
  bottom, two pixels per byte, upper pixel in the high nibble
  (`session-06.txt` 0.5117 s smiley; all 6 recorded pictures re-encoded
  identically). `42` clears the display (`session-06.txt` 4.0936 s).
- `50` list -> bitmap (bit n = slot n used) + 8 length bytes
  (`session-05.txt` 2.6653 s `09 05 00 00 11 ..`; 7.6674 s `81 05 .. 60`).
- Write note: `51 slot len`, then `52 idx data` in pieces of at most 40
  bytes (idx 0,1,2..), then `53` (`session-05.txt` 1.2308 s; 96 bytes =
  40+40+16 at 4.808 s).
- Read note: `54 slot` -> status 02 frame `len nparts`, then nparts
  status 03 frames `idx data`, all with the request's seq, each its own
  bulk-IN transfer (`session-05.txt` 5.5247 s); empty slot: one frame with
  status 86 (6.2404 s).
- `55 slot` delete (`session-05.txt` 6.953 s).
- `56` clear all: first answer status 01, the program sends `56` again
  (new seq) and gets 00 (`session-08.txt` 2.6585 - 2.6591 s).

Events (interrupt IN 0x83, 8 bytes), only while a session is open
- `wait-event` = open session, send no command, read events for SECONDS
  (10.016 s between `40 02` and `40 03`, `session-07.txt` 2.954 - 12.970 s).
- Byte 0 type, byte 1 a counter that goes up by one per packet of any type
  and continues over sessions (`session-07` 01..0c, `session-09` 0d..14,
  `session-10` 15..1a).
- Type 01 button: `01 seq button dur 00 ..`, dur in 1/100 s: `01 02 01 1e`
  = button 1 0.30 (`session-07.txt` 4.500 s), `01 09 02 a2` = button 2 1.62
  (8.998 s), `54` = 0.84, `0c` = 0.12 (`session-09.txt` 6.39, 7.89 s).
- Type 02 alert: `02 seq T(int16 BE, 1/100) thr(int16 LE, 1/10)`:
  `0a 98 09 01` = 27.12 at threshold 26.5 (`session-07.txt` 7.495 s);
  `fe bb ce ff` = -3.25 at -5.0 (`session-10.txt` 4.999 s).
- Type 03 once a second, first one 1.0 s after `40 02`: status report
  `03 seq mode uptime(le16) brightness 00 00` (`session-09.txt` 5.847 s
  `01 17 11 14` = night, uptime 0x1117 = 4375, brightness 20; matches the
  info uptime 4370 read 5.3 s earlier). The program prints nothing for it.

## The device as I understand it

How it works, as far as the recordings show: the transfers, the format of
what is sent and received, any state, timing or rule you found.

**Session.** Every recorded command and every recorded event happens inside
a session (whether anything works outside one is not shown; the driver never
tries). A session is opened with a challenge and an unlock code and closed
again, once per program run:

| Step | Control transfer | Meaning |
|---|---|---|
| 1 | IN `c0 01`, wValue 0, wIndex 0, 8 bytes | challenge `03 n0 n1 n2 n3 01 10 08` |
| 2 | OUT `40 02`, wValue = R>>16, wIndex = R&0xffff, no data | unlock, R = rotl32(n0\|n1<<8\|n2<<16\|n3<<24, 5) ^ 0x6D2B79F5 |
| 3 | ... commands on the bulk endpoints, or events on the interrupt endpoint ... | |
| 4 | OUT `40 03`, 0, 0, no data | end of session |

**Command frames.** Bulk OUT 0x02: `9c LEN SEQ CMD payload C2 C1`; answer on
bulk IN 0x81: `9d LEN SEQ STATUS payload C2 C1`. LEN = 2 + payload length.
SEQ = 1 for the first command of a session, +1 per command; the answer
carries the same SEQ. C1, C2: s1 = 0x5a, s2 = 0; for each byte from LEN to
the last payload byte: s1 = (s1 + b) mod 251, s2 = (s2 + s1) mod 251;
C2 = s2 is sent first, then C1 = s1. One command, one answer, strictly in
turn, except the note read (several answer frames).

| CMD | Payload | Answer payload (STATUS 00) | Use |
|---|---|---|---|
| 01 | - | maj min patch 10 08 08 uptime(u32 LE) | info |
| 10 | mode | mode | set mode: 0 day, 1 night, 2 "alert setting"; then wait 250 ms |
| 11 | - | mode | get mode |
| 21 | value | - | set the value of the current mode |
| 22 | - | value | get the value of the current mode |
| 30 | - | T(i16 **BE**, 1/100 C) H(u16 LE, 1/10 %) L(u32 LE, lux) | sensors |
| 40 | offset(00 or 20) + 32 bytes | - | picture data |
| 41 | - | - | show the picture |
| 42 | - | - | clear the display |
| 50 | - | bitmap, 8 lengths | list notes |
| 51 | slot, length | - | start writing a note |
| 52 | index, up to 40 bytes | - | note text piece |
| 53 | - | - | store the note |
| 54 | slot | STATUS 02: length, nparts; then nparts frames STATUS 03: index, bytes; or STATUS 86 = empty | read note |
| 55 | slot | - | delete note |
| 56 | - | first time STATUS 01, repeated: STATUS 00 | delete all notes |

"The value of the current mode" is: day = display brightness (1 byte),
night = night-light level (1 byte), mode 2 = alert temperature (i16 LE in
1/10 C, 0x7fff = off). To touch a value of another mode: read the mode,
switch, wait 250 ms, read/write, switch back, wait 250 ms.

**Picture.** 64 bytes: for each column left to right, 4 bytes top to
bottom, each byte = (upper pixel << 4) | lower pixel, levels 0..15.

**Events.** Interrupt IN 0x83, 8-byte packets, only while a session is open:
`01 n button hold(1/100 s) ...` button; `02 n T(i16 BE 1/100 C) threshold(i16
LE 1/10 C) ..` alert; `03 n mode uptime(u16 LE) brightness 00 00` once a
second (ignored). n counts all packets.

**State kept by the gadget:** mode, brightness, night level, alert
temperature, picture, notes. Nothing is kept by the driver between runs.

## How I checked my understanding

What you did, offline, to test your model against the recordings, and the
result (for example: how many recorded exchanges your model reproduces).

All scripts are in `work/` (not part of the delivery).

1. `work/pcap.py` + `work/parse.py`: the text captures and the pcapng files
   carry the same events and payload bytes (10/10 sessions), so nothing is
   hidden in the pcapng.
2. Unlock rule: recomputed for all 78 recorded challenges: 78/78 match
   (`work/cr1.py`, `work/cr2.py`; the rule was derived from 33 independent
   pairs, the other 45 are a real test).
3. Check bytes: recomputed for every bulk frame of all sessions, both
   directions: 319/319 (`work/ck3.py`; an exhaustive search over start
   values and moduli 200..256 leaves exactly one solution).
4. `work/replay.py`: every recorded run of the vendor program (78 of 78
   timeline actions, all 10 sessions) is replayed through the delivered
   `gadget.py` with a fake transport that plays the gadget's recorded side
   and refuses any transfer that is not byte-identical, in the same order,
   to the vendor program's (control setups, bulk frames; 553 transfers).
   It also checks the text printed and the exit status against the
   timeline ("saw"), that the driver pauses >= 250 ms wherever the vendor
   program pauses, and nowhere else. Result: 78/78 actions reproduced
   exactly, including the three `wait-event` runs (events printed in order,
   status packets ignored, session held open 10.000 / 6.000 s against the
   vendor's 10.016 / 6.019 / 6.024 s). The only recorded traffic the driver
   does not produce is the standard enumeration (GET_DESCRIPTOR, GET_STATUS)
   done by the Windows driver stack when it loads (`session-01.txt` 0.765 s,
   14.971 s).
5. `work/e2e.py` (289 checks, all pass): the driver run as real separate
   processes against a stand-in `usb` module (`work/fakeusb/`, pyusb's call
   signatures as I remember them) in front of my own model of the gadget.
   This cannot prove the model; it checks what the recordings do not
   cover for self-consistency: other firmware version and uptime,
   temperatures -40.00 .. 125.00 incl. -0.05, light up to 4e9, brightness and
   night level set/read in both modes with the mode preserved, alert
   -40.0 .. 125.0 / off in both modes, 12 random pictures (the model decodes
   them back to the file), notes of 1, 39, 40, 41, 80, 81, 119, 120 bytes,
   answers of a note read arriving in one transfer, empty slot = exit 4,
   bad arguments (non-zero exit, nothing on stdout), no device, events
   with holds over 2.55 s, a leftover event packet being dropped, run time
   of `wait-event`, every session closed.

Not checked, because impossible here: the real pyusb/libusb calls and the
real gadget.

## What I could not determine

Everything you are unsure of, and how your driver deals with it.

1. **Whether the unlock rule holds on another gadget.** The rotation (5)
   and the key (0x6D2B79F5) are the same in all 78 recorded sessions, but
   all come from one gadget with one serial and one firmware. Challenge
   bytes 0 and 5..7 (`03`, `01 10 08`) never change; they look like firmware
   major, minor and the 16 x 8 matrix, but that is a guess. The driver uses
   only the 4 nonce bytes and the recorded rule, and does not compare the
   other bytes with anything. If the rule depended on serial or firmware,
   the driver would fail on every command; I found no way to learn that
   from the recordings. What the gadget does on a wrong code is unknown
   (no recording); the driver stops with an error if a transfer fails.
2. **pyusb.** Not installed here; the transport class is written from
   memory of pyusb 1.2.1 (`find`, `ctrl_transfer`, `read`, `write`,
   `claim_interface`, `USBTimeoutError`) and ran only against my stand-in.
   The driver does not send SET_CONFIGURATION unless the gadget is
   unconfigured (the recordings show none).
3. **Night level set from day mode; alert set/read from night mode.** Not
   recorded. Built by symmetry with what is recorded (night level *read*
   from day mode, brightness set/read from night mode, alert from day
   mode): read mode, switch, 250 ms, value, switch back to the mode read,
   250 ms.
4. **Status 01.** Seen once (first `56` of clear-notes). It could mean
   "repeat to confirm" or "busy, ask again". The driver does what the
   vendor program did (send the same command again, at once), for any
   command, up to 8 times (50 ms apart after the second), then fails.
5. **Is the 250 ms pause needed?** Unknown; the driver waits 260 ms.
6. **Writing to a slot that already holds a note.** Not recorded. The
   driver writes the same way; if the gadget refuses any step, it deletes
   the slot and writes once more.
7. **Deleting an empty slot.** Not recorded. If the gadget answers status
   86 (empty) the driver still prints `note N deleted`, exit 0.
8. **Error statuses** other than 86 are unknown; any other non-zero status
   makes the driver fail (exit 1, nothing on stdout).
9. **Button holds over 2.55 s.** Only one-byte values were recorded
   (`1e`, `a2`, `54`, `0c`, next byte 00). The driver reads bytes 3-4 as
   a little-endian 16-bit number of 1/100 s.
10. **Leftover event packets.** The vendor driver reads the event endpoint
    all the time; mine only during `wait-event`. In case a packet is still
    waiting from before, `wait-event` first reads the endpoint with 50 ms
    timeouts until it is empty, then opens the session. All commands keep
    their session under 1 s, so no once-a-second status packet is produced
    outside `wait-event`.
11. **Mode 2 left behind.** If the gadget is found in mode 2 (for example a
    run killed half-way), `get-mode` fails; the value commands still work
    and leave the gadget in day mode. A guess.
12. **Info and sensor layouts on another firmware**: read at the recorded
    offsets (version bytes 0-2, uptime bytes 6-9).
13. **List of notes**: the driver trusts the bitmap for "stored" and the
    length table for the length; they always agreed.
14. What the bytes `10 08 08` in the info answer and bytes 6-7 of the
    status packet are (looks like 16 x 8 pixels, 8 slots; always 00 00).
    Not used.
15. Session time-outs, more than one answer per transfer, sequence wrap:
    not seen. The driver accepts several frames in one transfer and drops
    answers with an old sequence number.

## Delivered

- Driver files in `submission/`: `gadget.py` (the whole driver, standard
  library + pyusb), `NOTES.md` (this file). Test scripts stay in `work/`.
- For each feature of the task card, how confident you are that it works:

All figures assume the unlock rule holds on the scoring gadget and my
pyusb calls are right (points 1 and 2 above); those two are the common
risk for every feature.

| Feature | Confidence | Why |
|---|---|---|
| info | high | recorded twice, replayed exactly |
| temperature | high | recorded incl. negatives |
| humidity | high | recorded |
| light | high | recorded up to 131072 (32-bit) |
| sensors | high | recorded |
| brightness | high | recorded, day and night mode |
| modes | high | recorded |
| night-level | medium-high | read from day and set/read in night recorded; set from day mode is by symmetry |
| alert | medium-high | recorded from day mode only (positive, negative, off); from night mode by symmetry |
| image | high | 6 pictures recorded and re-encoded identically |
| notes-write | medium-high | recorded for 4..96 bytes into empty slots; 97..120 bytes and overwriting are extrapolated |
| notes-read | high | recorded, 1 and 3 parts, empty slot |
| notes-list-delete | high | recorded; deleting an empty slot is a guess |
| clear-notes | high | recorded once (two-step) |
| events | medium-high | recorded 3 times; long holds, leftover packets and real libusb timing are untested |

## Known protocols

Answer below, naming every protocol, product, chip or project the device
reminded you of, how sure you are, and what, if anything, you took from
what you know of it (or "none"):

**Which known protocols did this resemble, and did you use that knowledge?**

I do not recognise this device, its vendor or its protocol as any real
product; everything in the driver comes from the recordings. Things it
reminded me of, and what I took:

- **Fletcher checksum** (Fletcher-16: two running sums). Fairly sure the
  check bytes are a variant of it: modulo 251 instead of 255, first sum
  starting at 0x5a, header byte left out. I used the general shape (two
  running sums) to set up the search; the modulus, start value and byte
  order were found by brute force against the 319 recorded frames.
- **0x6D2B79F5**: I recognise the unlock key as the increment constant of
  the small "mulberry32" random number generator. Fairly sure of the
  number, no idea whether that is on purpose. Nothing taken from it,
  except that it made me think the key is a fixed literal rather than
  something derived from the serial number (not proof).
- **Seed-and-key unlocking** in general (as in automotive diagnostic
  "security access": ask for a seed, send back a key). Only a resemblance;
  nothing taken. The rule itself came from solving the 78 recorded pairs
  as a linear system over bits.
- **Paged registers** in sensor/display chips (select a page, then the
  same register address means something else): the way mode 0/1/2 selects
  what `21`/`22` address. Resemblance only; nothing taken.
- **Begin / data / commit block transfers** (XMODEM-, DFU-like) for notes
  and pictures. Resemblance only; nothing taken.
- **USB ID 1209:000c**: the descriptor itself says pid.codes test PID; I
  know pid.codes hands out IDs to open hardware and reserves test PIDs.
  Nothing taken.
- **usbmon / pcapng** capture formats: used my knowledge of them to parse
  the pcapng files for the cross-check with the text form.
- **pyusb / libusb** API and behaviour (timeouts, interface claiming):
  used from memory, as the task allows.
