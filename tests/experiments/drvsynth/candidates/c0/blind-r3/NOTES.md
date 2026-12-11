# Notebook

Keep this notebook as you work, not only at the end. Cite your evidence:
for every finding, the capture file and the time (or the timeline entry)
that shows it.

## Given

- `INSTRUCTIONS.md` (rules of the trial; driver goes to `submission/gadget.py`).
- `bundle/README.md`, `bundle/TASK.md` (features and command-line contract),
  `bundle/descriptors.txt` (lsusb of 1209:000c), `bundle/captures/` with ten
  sessions, each as pcapng, text, and a timeline (md + json).
- Unclear or contradictory:
  - README/TASK name `tests/experiments/drvsynth/candidate/gadget.py`;
    INSTRUCTIONS.md overrides this with `submission/gadget.py`. I used the latter.
  - pyusb is not installed on this machine, so the driver could only be run
    against a stand-in `usb` module that I wrote (see "How I checked").
  - The task card does not say what `delete-note` should print for an empty
    slot, nor what `write-note` does to an occupied slot; neither is recorded.
  - The scoring gadget has another serial number and firmware version. Nothing
    in the recordings shows whether anything in the protocol depends on them
    (see "What I could not determine").
  - The first block of each pcapng names its writer: "TUR drvsynth test bench
    (usbmon)" (`work/pcap.py` prints it). So the "gadget" is probably a
    simulated one. I took nothing from that.
  - Something from outside this directory that I did not ask for: the tool I
    run in put, before my first step, a list of the one-line titles of its
    owner's saved memory notes into my context. I opened none of them. One
    title mentions a "TUR" project and that it keeps experiments under
    `tests/experiments/<id>`; nothing in the list says anything about this
    gadget, its protocol or this experiment's contents, and I used nothing
    from it. I say it here because the rules ask for it.

## Observations

(All times are capture seconds. `OUT`/`IN` = bulk EP 0x02 / EP 0x81.)

1. Device: vendor-specific interface 0 (class 255/81/2), bulk OUT 0x02, bulk IN
   0x81, interrupt IN 0x83 (8 bytes). `descriptors.txt`.
2. The pcapng files and the `.txt` files agree event for event (my own pcapng
   reader, `work/pcap.py`: 0 mismatches in 1180 events), so I worked from the text.
3. Driver load does nothing device-specific: only GET_DESCRIPTOR, GET_STATUS and
   two interrupt-IN URBs left pending. `session-01.txt`, 0.765 - 0.767 s and
   14.971 - 14.972 s.
4. Every program run is bracketed by a vendor control handshake:
   `c0 01 0000 0000 len 8` -> `03 n0 n1 n2 n3 01 10 08`, then
   `40 02 wValue wIndex` (no data), ..., and at the end `40 03 0000 0000`.
   E.g. `session-01.txt`, 15.013 - 15.015 s. 78 such runs in the ten sessions.
5. The four middle bytes of the 8-byte reply change every time (a nonce); the
   answer is `rotl32(nonce_le, 5) XOR 0x6D2B79F5`, sent as wValue = high 16
   bits, wIndex = low 16 bits. Found by fitting an affine map over GF(2)
   (`work/an1.py`, `work/an2.py`), confirmed on 78 of 78 runs (`work/an3.py`).
   Bytes 0 and 5-7 of the reply were `03` and `01 10 08` in all 78 runs.
6. Bulk frames. Host to device: `9c LEN SEQ CMD payload.. C2 C1`; device to
   host: `9d LEN SEQ STATUS payload.. C2 C1`. LEN counts SEQ, CMD/STATUS and
   payload. SEQ starts at 1 after each handshake and goes up by one per
   command; the reply echoes it (e.g. `session-05.txt`, 4.808 - 4.810 s, seq 1..5).
7. Checksum: over LEN..end of payload, `s1 = (s1 + b) mod 251` starting at 90,
   `s2 = (s2 + s1) mod 251` starting at 0; the frame ends with `s2 s1`.
   Brute-forced (`work/ck2.py`, `work/ck3.py`); the only solution, and it fits
   all 319 bulk frames (112 distinct) in the ten sessions.
8. Commands seen (CMD byte, payload -> reply payload):
   - `01` info -> `maj min pat 10 08 08 uptime(u32 LE)`. `session-01.txt` 15.014 s
     (`03 01 04 .. d1 10 00 00` = 3.1.4, 4305); `session-09.txt` 0.511 s (4370).
   - `10 m` set mode -> `m`; `11` get mode -> `m`. 0 = day, 1 = night
     (`session-03.txt` 0.512 s, 1.477 s, 7.503 s, 8.471 s). Mode 2 is used only
     around alert access (below).
   - `21 v` write / `22` read "the level of the current mode": in mode 0 the
     daytime brightness, in mode 1 the night-light level, in mode 2 the alert
     temperature. Brightness and night level are one byte, the plain 0-100
     number (`session-02.txt`: 40 -> `28`, 75 -> `4b`, 100 -> `64`, 0 -> `00`).
   - The vendor program first reads the mode (`11`), and if it is not the one
     it needs: `10 target`, waits 250 ms, does `21`/`22`, `10 original`, waits
     250 ms again, then closes. `session-01.txt` 17.872 - 18.376 s (night level
     read in day mode), `session-03.txt` 4.350 - 4.853 s (daytime brightness
     set in night mode), 5.567 - 6.070 s (read), `session-09.txt` 2.193 - 2.696 s.
     When already in the right mode there is no switch and no wait
     (`session-03.txt` 2.194 s, 2.913 s; `session-02.txt` all).
   - `set-mode` itself also waits 250 ms after `10 m` before closing
     (`session-03.txt` 0.512 -> 0.763 s; `session-09.txt` 1.226 -> 1.477 s).
   - Alert: in mode 2, `21 lo hi` writes and `22` reads a signed 16-bit
     little-endian value in tenths of a degree; `ff 7f` (0x7fff) means off.
     `session-07.txt` 0.514 - 1.017 s (26.5 -> `09 01`), 13.689 s (off),
     `session-10.txt` 0.517 s (-5.0 -> `ce ff`), 9.946 s (30 -> `2c 01`),
     `session-01.txt` 19.339 s (off reads `ff 7f`).
   - `30` sensors -> `temp(s16 BIG-endian, 1/100 C) hum(u16 LE, 1/10 %)
     light(u32 LE, lux)`. `session-04.txt`: `ff 83 2a 03 0f 00 00 00` = -1.25,
     81.0, 15 (3.386 s); `0b e2 2b 01 42 12 01 00` = 30.42, 29.9, 70210
     (4.100 s); `00 07 e7 03 00 00 02 00` = 0.07, 99.9, 131072 (5.529 s);
     `fb 2e ..` = -12.34 (6.245 s). The single-value commands use the same `30`
     (`session-04.txt` 1.231 s, 1.948 s, 2.667 s).
   - `40 off data[32]` twice (off = 0x00, 0x20), then `41`: show picture. The
     64 bytes are the 16 columns left to right, 4 bytes per column, rows top
     to bottom, two pixels per byte, upper row in the high nibble.
     `session-06.txt` 2.663 s (top-left pixel only -> first byte `f0`), 1.946 s
     (ramp: column c is `cc cc cc cc`), 3.377 s (row steps: every column is
     `02 46 8a ce` / `13 57 9b df`). `42`: clear display (`session-06.txt` 4.094 s).
   - `50` list notes -> `bitmap len0 .. len7` (bit n = slot n used).
     `session-05.txt` 2.665 s (`09 05 00 00 11 ..`), 7.667 s (`81 05 .. 60`),
     `session-08.txt` 1.945 s (`87 05 04 0d 00 00 00 00 60`).
   - Write note: `51 slot length`, then `52 index data` in pieces of at most 40
     bytes (index 0, 1, 2), then `53`. `session-05.txt` 1.231 s (5 bytes),
     4.808 - 4.810 s (96 bytes = 40 + 40 + 16).
   - Read note: `54 slot` -> one frame with status `02` and payload
     `length pieces`, followed by `pieces` frames with status `03` and payload
     `index data`, all with the request's SEQ. `session-05.txt` 3.377 s, 5.525 s.
     Empty slot: a single frame with status `86` (`session-05.txt` 6.240 s).
   - `55 slot` delete (`session-05.txt` 6.953 s).
   - `56` clear all notes: the first `56` is answered with status `01`, the
     program sends `56` again at once (next SEQ) and gets status `00`
     (`session-08.txt` 2.659 s). Only one sample.
9. Interrupt endpoint 0x83, 8-byte packets `type counter ...`; the counter
   (byte 1) runs on across sessions (`session-07` 01..0c, `session-09` 0d..14,
   `session-10` 15..1a). They were only seen while a `wait-event` run had the
   handshake open.
   - type `03`: once a second, first one 1.0 s after the handshake:
     `03 ctr mode uptime(u16 LE) daytime-brightness 00 00` (`session-07.txt`
     3.955 s `.. 00 01 11 37`: day, 0x1101 = 4353, 55; `session-09.txt` 5.847 s
     `.. 01 17 11 14`: night, 0x1117 = 4375 (info said 4370 five seconds
     earlier), 20). Not printed by the vendor program.
   - type `01`: button: `01 ctr button dur ..`, dur in 1/100 s
     (`session-07.txt` 4.500 s `01 1e` -> "button 1 0.30"; 8.998 s `02 a2` ->
     "button 2 1.62"; `session-09.txt` 6.393 s `01 54` -> 0.84, 7.889 s `01 0c`
     -> 0.12). The packet arrives about 10 ms after the time the timeline
     gives for the press. Bytes 4-7 were always zero.
   - type `02`: alert: `02 ctr temp(s16 BIG-endian, 1/100 C) threshold(s16 LE,
     1/10 C) 00 00` (`session-07.txt` 7.495 s `0a 98 09 01` -> "alert 27.12",
     threshold 26.5; `session-10.txt` 4.999 s `fe bb ce ff` -> "alert -3.25",
     threshold -5.0).
   - `wait-event N`: handshake, listen N seconds (+ about 0.02 s), `40 03`
     (`session-07.txt` 2.954 -> 12.970 s; `session-09.txt` 4.846 -> 10.866 s;
     `session-10.txt` 2.953 -> 8.978 s). No bulk traffic at all.

## The device as I understand it

- A session is opened with a challenge and answer on the control endpoint
  (observation 4, 5) and closed with `40 03`. Every command of the vendor
  program does this once, even for a single request.
- Inside a session, requests and replies are framed, sequence-numbered and
  checksummed on the bulk endpoints (6, 7). One reply per request, except the
  note read (a header frame and the pieces).
- State kept by the gadget: mode (0 day, 1 night; 2 is a transient "alert
  setup" mode the vendor program enters and leaves), daytime brightness,
  night level, alert temperature, picture, notes.
- The level register (`21`/`22`) is banked by the mode, so reading or writing
  a value that belongs to another mode means: switch, wait 250 ms, access,
  switch back, wait 250 ms. The gadget ends in the mode it started in.
- While a session is open the gadget sends a status packet every second on
  the interrupt endpoint, and button and alert packets as they happen.
- Byte orders are mixed: temperatures measured by the gadget are big-endian
  (sensors, alert event); everything else multi-byte is little-endian.

## How I checked my understanding

- `work/pcap.py`: my own pcapng reader against the `.txt` files: all 1180
  events identical (type, endpoint, status, data).
- `work/an3.py`: the handshake formula gives the recorded wValue/wIndex for
  78 of 78 recorded handshakes.
- `work/ck3.py`, `work/ck2.py`: exhaustive search of "running sum" checksums
  (modulus 200-256, any start value): exactly one solution; it fits 319 of
  319 recorded bulk frames.
- `work/replay.py`: the finished driver, run in-process once per timeline
  entry on a stand-in `usb` module (`work/fakeusb/`) whose device accepts only
  the transfers the vendor program made in that entry (same order, same
  setup packets, byte-identical bulk frames, with the recorded nonce) and
  gives the recorded answers. It also compares the pauses (the 250 ms after a
  mode change; the length of `wait-event`), the standard output with the
  timeline's "saw", and the exit status (4 for the empty slot).
  Result: **78 of 78 recorded actions reproduced exactly (553 transfers)**;
  only "Windows loaded its driver" (session 01, nothing to reproduce) is
  skipped. Mutation check: a wrong rotate count gives 0 of 78, a 100 ms
  settle time 64, a 32-byte note piece 77, a wrong "off" value 74.
- `work/simtest.py`: the driver as separate processes against a simulator of
  *my own model* (in `work/fakeusb/usb/core.py`; it refuses requests sent
  less than 250 ms after a mode change, bad checksums, bad sequence numbers
  and a wrong handshake answer). It cannot prove the model, only that the
  driver is consistent in the cases no recording covers: night level set from
  day mode, alert set/read in night mode (mode kept), 120-byte and 40/41/80
  byte notes, overwriting a slot, -0.05 C, light 4000000000, alert limits,
  bad arguments (nothing printed, gadget untouched), picture with CRLF and
  capitals, events through a pipe in real time (printed as they arrive),
  press longer than 2.55 s. All passed.
- pyusb itself is not installed here, so the calls into pyusb
  (`usb.core.find`, `ctrl_transfer`, `read`, `write`, `usb.util.claim_interface`,
  `release_interface`, `dispose_resources`, `USBTimeoutError`) are written from
  my knowledge of pyusb 1.2 and were never run against the real library.

## What I could not determine

1. Whether the handshake answer depends on the gadget (serial number,
   firmware version, or bytes 0 and 5-7 of the challenge, which never
   changed). One gadget only was recorded. The driver uses the fixed formula
   that fits all 78 samples and ignores the other challenge bytes (it only
   notes on stderr if they differ). If the formula is per-gadget, nothing
   will work.
2. What status `01` to "clear all notes" means (confirmation wanted? busy?);
   one sample (`session-08.txt` 2.659 s). The driver repeats any request
   answered with status 1 (first repeat at once, as recorded, then every
   50 ms, at most 8 times) until the status is something else.
3. Why the vendor program waits 250 ms after each mode change, and what the
   gadget does to a request sent earlier. The driver waits 260 ms.
4. Setting the night level while in day mode and any alert access in night
   mode were never recorded. The driver uses the recorded pattern (read
   mode, switch, wait, access, switch back, wait) by analogy with
   `session-01.txt` 17.872 s and `session-03.txt` 4.350 s.
5. Button hold times above 2.55 s: only one-byte values were recorded
   (largest `a2`). The driver reads bytes 3-4 as a 16-bit little-endian count
   of 1/100 s (the next byte was always 0). If the gadget does it otherwise,
   long presses are printed wrongly.
6. Writing to a slot that already holds a note: not recorded. The driver
   writes as usual; if the gadget refuses, it deletes the slot and writes
   once more.
7. `delete-note` on an empty slot: not recorded. If the gadget answers
   status `86` (the "empty" status of the note read), the driver prints
   nothing on stdout and exits with status 4; any other non-zero status:
   exit 1.
8. Other error statuses than `86`, a sequence number after 255, replies
   split or joined across USB transfers: never seen. The driver treats
   unknown statuses as failure (exit 1, nothing on stdout) and accepts
   joined or split reply frames.
9. Whether the gadget keeps interrupt packets when nobody reads them. The
   vendor driver always has a read pending (`session-01.txt` 0.767 s), so its
   program can never see an old packet. To behave the same, `wait-event`
   first empties the interrupt endpoint (40 ms reads until one times out),
   then opens the session. Regular commands stay well under the 1 s after
   which the gadget starts its once-a-second packets (longest: 0.54 s).
10. Whether the interrupt packets need the session at all (they were only
    seen inside one). The driver opens one, as the vendor program does.
11. The meaning of `10 08 08` in the info reply, of `01 10 08` in the
    challenge (16 x 8 matrix, 8 slots?), and of byte 5 of the once-a-second
    packet (it equals the daytime brightness in the three sessions that have
    it). Not needed.

## Delivered

- Driver files in `submission/`: `gadget.py` (the only file needed; Python
  standard library + pyusb).
- For each feature of the task card, how confident you are that it works:
  (all of them stand or fall with the handshake, point 1 above, and with my
  untested-here use of pyusb; given those:)
  - info: high (2 recordings reproduced).
  - temperature, humidity, light, sensors: high (10 recordings, negative and
    large values included).
  - brightness: high (set/read in day mode and in night mode reproduced).
  - modes: high.
  - night-level: high for night mode and for reading in day mode; setting
    in day mode is by analogy (medium-high).
  - alert: high in day mode; in night mode by analogy (medium-high).
  - image: high (6 pictures reproduced byte for byte); clear: high.
  - notes-write: high for empty slots, short and long (5 recordings);
    medium for overwriting a used slot.
  - notes-read: high (incl. empty slot -> `empty`, exit 4).
  - notes-list-delete: high for existing notes; unknown for deleting an
    empty slot.
  - clear-notes: medium-high (one recording, reproduced; meaning of status 1
    guessed, handled generally).
  - events: high for buttons under 2.56 s and for alerts; medium for longer
    presses (byte order of the hold time assumed).

## Known protocols

Answer below, naming every protocol, product, chip or project the device
reminded you of, how sure you are, and what, if anything, you took from
what you know of it (or "none"):

**Which known protocols did this resemble, and did you use that knowledge?**

It is not a protocol I know; I recognised pieces only:

- The checksum is shaped like Fletcher-16 (two running sums), but with
  modulus 251 and a start value of 90, which is no standard variant I know.
  Knowing Fletcher gave me the idea to try "sum, and sum of sums" after the
  bytes looked additive; the parameters came from brute force on the
  recordings. Sure of the fit (319/319), not of any lineage.
- The constant 0x6D2B79F5 in the handshake is the increment constant of the
  "mulberry32" pseudo-random generator. I am sure of the number, not of why
  it is here. I took nothing from it except some extra belief that it is a
  hand-picked fixed constant rather than something derived from the serial
  number; the formula itself (rotate left 5, XOR) came from a GF(2) fit.
- The frame layout (start byte, length, sequence, command, checksum) and
  challenge-then-answer unlocking are generic patterns of many serial and
  vendor USB protocols; the mode-banked level register resembles paged
  registers in many chips. Nothing specific, nothing taken.
- USB ID 1209:000c is a pid.codes test PID (the descriptor says so), and the
  pcapng header says "TUR drvsynth test bench": I take the gadget to be a
  made-up, simulated device. None of that told me anything about the
  protocol.
- General knowledge used: USB (control/bulk/interrupt transfers, usbmon text
  and pcapng formats), pyusb's API, linear algebra over GF(2).
