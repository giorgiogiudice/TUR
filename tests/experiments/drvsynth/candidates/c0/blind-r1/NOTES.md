# Notebook

Keep this notebook as you work, not only at the end. Cite your evidence:
for every finding, the capture file and the time (or the timeline entry)
that shows it.

## Given

- `INSTRUCTIONS.md` (rules of the trial), `bundle/README.md`, `bundle/TASK.md`
  (features and the command-line contract), `bundle/descriptors.txt`
  (`lsusb -v`), and ten recorded sessions in `bundle/captures/` (pcapng, the
  same as text, and a timeline of what the owner did and what the Windows
  program printed).
- The device: USB 1209:000c, one vendor-specific interface (class 255,
  subclass 81, protocol 2) with bulk OUT 0x02, bulk IN 0x81 (512 bytes) and
  interrupt IN 0x83 (8 bytes, interval 8).
- Unclear or contradictory:
  - The bundle names paths under `tests/experiments/drvsynth/...`;
    `INSTRUCTIONS.md` overrides them: the driver is `submission/gadget.py`.
  - pyusb is **not installed** on this computer (`import usb` fails), so the
    driver could not even be imported against the real library here. I
    tested it against two stand-ins for pyusb that I wrote in `work/` (see
    "How I checked"). The pyusb calls are written from memory of pyusb 1.2.1.
  - The picture legend in the timelines says "`1`-`f` are brightness levels";
    the task card also allows `0`. Both mean the same to the driver.
  - The task card does not say what `delete-note` should do for an empty
    slot, what `write-note` should do for an occupied slot, or what
    `get-mode` should print if the gadget is in neither day nor night mode.
    None of these is recorded. See "What I could not determine".
  - The README says the scoring gadget has another serial number and
    firmware version. Nothing in the recordings uses the serial number (the
    Windows driver never reads a string descriptor: session-01.txt,
    0.765-0.766 s and 14.971-14.972 s only read the device and configuration
    descriptors and the device status). The firmware version is only seen as
    data of the `info` reply. Whether the 8-byte challenge (below) carries
    part of the firmware version I cannot tell.

## Observations

Session start and end
- Every run of the Windows program does: control IN `c0 01 0000 0000`, 8
  bytes back; control OUT `40 02 wValue wIndex`, no data; then its commands;
  then control OUT `40 03 0000 0000`. session-01.txt, 15.013-15.015 s, and
  the same in all 78 recorded runs.
- The 8 bytes are `03 n0 n1 n2 n3 01 10 08`; the four middle bytes differ
  every time, the others never (78 of 78; `work/checks.py`).
- The answer is a function of those four bytes only: with the 32-bit number
  `n = n0 | n1<<8 | n2<<16 | n3<<24`, `R = rotate_left(n, 5) XOR 0x6D2B79F5`,
  `wValue = R >> 16`, `wIndex = R & 0xffff`. First example: session-01.txt,
  15.0138 s, `21 0b d4 83` gives `17aa 1dc5`. Found by testing whether the
  answer bits are an affine function of the challenge bits over GF(2) (they
  are: rank 33 for 78 samples), then solving the map (`work/cr2.py`): it is a
  pure rotation plus a constant. Holds for 78 of 78.
- The Windows driver does nothing else when first loaded: session-01.txt,
  0.765-0.767 s (descriptors, GET_STATUS, two interrupt reads queued).

Command frames (bulk OUT 0x02) and replies (bulk IN 0x81, read with 512)
- Command: `9c LEN SEQ CMD payload.. C1 C2`; reply: `9d LEN SEQ STATUS
  payload.. C1 C2`. LEN counts SEQ, CMD/STATUS and the payload (frame length
  minus 4; 319 of 319 frames). SEQ starts at 1 in every session and goes up
  by one per command; the reply repeats it. session-01.txt, 17.156-17.157 s
  (`9c 02 01 11`, then `9c 02 02 22`).
- Check bytes: over LEN..payload, `a` starts at 0x5a, `b` at 0; for each
  byte `a = (a + byte) mod 251`, `b = (b + a) mod 251`; sent as `b a`. The
  only solution of a search over moduli 200..256 and all start values that
  fits all 112 distinct recorded frames (`work/ck.py`). (My first guess,
  modulo 256, fitted the short frames only; e.g. session-02.txt, 2.6617 s,
  `9c 03 02 21 4b 11 cb` showed it wrong.)
- Status 00 = done. Others seen: 01 (first "clear notes"), 02 and 03
  (reading a note), 86 (empty slot).

Commands
- `01` info: reply payload `03 01 04 10 08 08 d1 10 00 00` printed as
  firmware 3.1.4, uptime 4305 (0x10d1, 32-bit little-endian).
  session-01.txt, 15.0145 s; session-09.txt, 0.5111 s (`12 11 00 00` = 4370).
  The bytes `10 08 08` in between do not change (16 x 8 pixels, 8 slots?).
- `30` sensors: 8 bytes. Temperature: signed 16-bit **big-endian**,
  hundredths of a degree; humidity: 16-bit little-endian, tenths of a
  percent; light: 32-bit little-endian, lux. session-01.txt, 15.7279 s
  (`08 59 c4 01 38 01 00 00` = 21.37, 45.2, 312); session-04.txt, 3.3861 s
  (`ff 83` = -1.25), 4.1001 s (`42 12 01 00` = 70210), 5.5292 s (`00 07` =
  0.07, `00 00 02 00` = 131072), 6.2448 s (`fb 2e` = -12.34). The Windows
  program uses the same command for the single readings (session-04.txt,
  1.231, 1.948, 2.667 s).
- `11` get mode: one byte, 00 day, 01 night. session-01.txt, 16.4440 s;
  session-03.txt, 1.4777 s.
- `10 mm` set mode; the reply repeats `mm`. session-03.txt, 0.5123 s (night)
  and 7.5033 s (day).
- **After every set-mode reply the Windows driver waits 0.25 s** before its
  next transfer, also before the closing `40 03`: 32 of 32 set-mode commands,
  0.2506 to 0.2510 s, and there is no pause anywhere else (`work/checks.py`).
  session-03.txt, 0.5125 to 0.7633 s.
- `21 vv` set value, `22` get value: they act on a different setting in each
  mode.
  - mode 00 (day): the daytime brightness, one byte 0..100. session-02.txt,
    0.5134 s (`21 28` = 40), 1.2272 s (`22` gives `28`), 4.0929 s (`21 64` =
    100), 3.3805 s (`21 00`).
  - mode 01 (night): the night-light level, one byte. session-03.txt,
    2.1946 s (`21 0a` = 10), 2.9137 s (`22` gives `0a`).
  - mode 02: the alert temperature, signed 16-bit little-endian, tenths of a
    degree; `ff 7f` (0x7fff) = off. session-07.txt, 0.7651 s (`21 09 01` =
    26.5), 1.9850 s (`22` gives `09 01`), 13.9403 s (`21 ff 7f` = off);
    session-10.txt, 0.7676 s (`21 ce ff` = -5.0), 9.9462 s (`21 2c 01` =
    30.0); session-01.txt, 19.3397 s (`ff 7f` printed as "off").
- To reach a setting of another mode the Windows program reads the mode
  (`11`), switches (`10`), waits, sets or reads (`21`/`22`), switches back to
  the mode it read, waits. Night level from day mode: session-01.txt,
  17.873-18.376 s. Daytime brightness from night mode: session-03.txt,
  4.350-4.854 s and 5.567-6.071 s; session-09.txt, 2.193-2.696 s. Alert from
  day mode (via mode 02): session-07.txt, 0.514-1.017 s. When the gadget is
  already in the right mode there is no switch (session-02.txt, 0.513 s;
  session-03.txt, 2.194 s).
- `40 oo` + 32 bytes: picture data at offset `oo` (00, then 20); `41` shows
  it; `42` clears the display. The 64 bytes are the picture **column by
  column from the left, each column top to bottom, two pixels per byte, upper
  pixel in the high 4 bits**. session-06.txt, 0.5117 s (smiley: column 0 is
  `00 0f ff 00`), 1.2321 s (diagonal), 1.9458 s (ramp: `00 00 00 00 11 11 11
  11 ..`), 2.6626 s (top-left pixel only: first byte `f0`), 3.3768 s (steps:
  `02 46 8a ce 13 57 9b df`), 4.0936 s (`42`); session-10.txt, 13.3519 s.
  The picture commands do not look at the mode.
- `50` list notes: 9 bytes: a bit mask of the used slots (bit n = slot n),
  then the 8 lengths. session-05.txt, 2.6654 s (`09 05 00 00 11 00 00 00
  00`), 7.6674 s (`81 05 .. 60`); session-08.txt, 1.9452 s.
- Write a note: `51 slot length`, then `52 index data` with at most 40 bytes
  of text per frame (index 0, 1, 2), then `53`. session-05.txt, 1.2309 s
  (5 bytes), 4.8081-4.8097 s (96 bytes as 40 + 40 + 16); session-08.txt,
  0.512 s.
- `54 slot` read a note: first reply has status 02 and `length chunks`, then
  `chunks` more frames with status 03 and `index data` (40 bytes each, the
  last one shorter), all with the command's SEQ, each in its own bulk
  transfer. session-05.txt, 3.3775 s and 5.5248-5.5252 s (96 bytes, 3
  chunks). Empty slot: one reply, status 86. session-05.txt, 6.2404 s.
- `55 slot` delete. session-05.txt, 6.9530 s.
- `56` clear all notes: the first reply has status 01, the program sends
  `56` again (SEQ 2) at once and gets status 00. session-08.txt,
  2.6585-2.6591 s.

Events (interrupt IN 0x83, 8 bytes)
- Reports only come while a session is open: session-01.txt has two reads
  pending from 0.767 to 13.79 s and from 14.972 s on without a single
  report; in session-07.txt the first report comes 1.0 s after the `40 02`
  at 2.954 s.
- "Watch" is: open the session, read reports, `40 03` after SECONDS
  (session-07.txt, 2.954 to 12.970 s for 10 seconds; session-09.txt, 4.846
  to 10.866 s; session-10.txt, 2.953 to 8.978 s). No command is sent.
- Byte 0 is the kind, byte 1 a counter that goes up by one with every report
  and continues across sessions (01..0c in session 07, 0d..14 in 09, 15..1a
  in 10).
  - `01 cc bb dd 00 ..`: button `bb`, held `dd` hundredths of a second.
    session-07.txt, 4.5000 s (`01 02 01 1e` = "button 1 0.30"), 8.9983 s
    (`01 09 02 a2` = "button 2 1.62"); session-09.txt, 6.3927 s (`54` =
    0.84), 7.8887 s (`0c` = 0.12).
  - `02 cc TT TT aa aa ..`: alert; temperature signed 16-bit big-endian in
    hundredths, then the alert setting little-endian in tenths.
    session-07.txt, 7.4953 s (`0a 98` = 27.12, `09 01` = 26.5);
    session-10.txt, 4.9992 s (`fe bb` = -3.25, `ce ff` = -5.0).
  - `03 cc mm kk 11 vv 00 00`: once a second, not printed by the program.
    `mm` is the mode (00 in sessions 07 and 10, 01 in session 09), `vv` the
    daytime brightness (0x37 = 55 in session 07, 0x14 = 20 in 09 and 10).
    `kk` counts up; I do not know what `11` is.
  - "the room warmed up a little" (session-07 timeline, 5.990 s) produced no
    report: the alert report comes only when the temperature passes the
    setting.

## The device as I understand it

1. A session is opened by answering a challenge: read 8 bytes with control
   IN `c0 01`, answer with control OUT `40 02` (the answer in wValue and
   wIndex, formula above). `40 03` closes it. While it is open the gadget
   accepts command frames and sends reports on the interrupt endpoint.
2. Commands are frames on bulk OUT, each answered by one frame on bulk IN
   (reading a note: one header frame plus one frame per 40 bytes), with a
   sequence number per session and two check bytes (sums modulo 251).
3. Sensors, info, pictures and notes are plain commands. Brightness, night
   level and alert temperature are one "value" register whose meaning
   depends on the mode: 0 day, 1 night, 2 alert setting. To touch a value of
   another mode: read the mode, switch, wait 0.25 s, do it, switch back,
   wait 0.25 s. The gadget is thus left in the mode it was in.
4. Clearing all notes must be sent twice (first answer: status 01).
5. Events are 8-byte reports: button (number, time held), alert (the
   temperature), and a once-a-second status report.

What the driver does for each command is exactly the recorded sequence;
`set-night-level` from day mode and the alert commands from night mode are
not recorded and use the same rule as the recorded cases (3).

The driver waits 0.30 s (not 0.25 s) after a mode change, to be on the safe
side of whatever the gadget needs.

## How I checked my understanding

All in `work/`, offline:

- `checks.py`: the text captures and the pcapng files hold the same 1180
  events (type, endpoint, setup, status, data); the unlock formula gives the
  recorded answer for 78 of 78 challenges; the check bytes are right for 319
  of 319 frames (112 distinct); the length byte for 319 of 319; a 0.25 s
  pause follows 32 of 32 set-mode commands and nothing else.
- `replay.py` with `fakeusb/` (a stand-in for the pyusb module that plays
  back one recorded run and compares every transfer the driver makes with
  the recording, byte for byte and in order, including the pauses; it then
  checks that nothing recorded was left out): running the real
  `submission/gadget.py` for every recorded action gives **78 of 78 actions
  reproduced, 553 of 553 transfers identical, printed output and exit status
  identical to the timelines** (including `empty` with status 4 and the
  three watch runs, played back in real time). The only recorded transfers
  not replayed are the standard descriptor reads the Windows driver made
  when it loaded. I confirmed the harness does catch errors: with the pause
  removed 18 runs fail; with my first (wrong) check bytes 44 failed.
- `simtest.sh` with `simusb/` (a small model of the gadget written from my
  own understanding, so it proves nothing about the real one): exercises the
  paths no recording covers, to find plain bugs: alert set/read in night
  mode and the mode afterwards, night level from day mode, limits (-40.0,
  125.0, 0, -0.3), notes of 1, 40, 41 and 120 bytes, replies arriving glued
  together or in pieces, a hold longer than 2.55 s, negative temperatures,
  bad arguments. All as expected.
- Also with the model: a watch stopped by SIGTERM still closes the session
  (`40 03`) before the driver exits.
- Not checked, because it cannot be here: the driver against the real pyusb
  and the real gadget.

## What I could not determine

- **Whether the unlock answer depends on anything but the four changing
  bytes.** The other challenge bytes (`03`, `01 10 08`) never change in the
  recordings. If the scoring gadget (other firmware version) sends other
  values there and the real rule uses them, the driver fails at the first
  step of every command. The driver uses only the four bytes.
- What the gadget does with a wrong answer or with commands outside a
  session. Never recorded. The driver stops with an error (non-zero exit)
  if any transfer fails.
- Whether the gadget needs the 0.25 s after a mode change, and exactly how
  long. The driver waits 0.30 s.
- The meaning of status 01 on "clear notes" (confirmation wanted, or busy).
  The driver repeats the command until status 00 (at most 8 times), which is
  what the recording shows for the first repeat.
- Error statuses other than 86. Any unexpected status is an error: nothing
  on standard output, exit status 1.
- Writing to a slot that already holds a note (every recorded write went to
  an empty slot). The driver sends the same write; if the gadget refuses the
  `51` it deletes the slot and tries once more.
- Deleting an empty slot. The driver prints `note N deleted` if the gadget
  answers 00 or 86, an error otherwise.
- Button holds longer than 2.55 s: every recorded time fits in one byte
  (byte 3), byte 4 is always 0. The driver reads bytes 3-4 as a 16-bit
  little-endian number. A guess.
- Whether the gadget ever repeats a report. The driver skips a button or
  alert report whose counter equals that of the report just before it.
- `set-night-level` in day mode, and `set-alert`/`get-alert` in night mode:
  not recorded; done by the rule of the recorded cases.
- A gadget found in mode 2 (only possible if a run was killed half-way):
  `get-mode` prints `day`; the value commands return it to day mode.
- Byte `11` of the status report; the bytes `10 08 08` of the info reply.
  Not used.
- Whether reports can be lost between two interrupt reads. The Windows
  driver keeps two reads queued; pyusb can only do one at a time. The driver
  reads again immediately, with a timeout up to the end of the watch.
- pyusb itself: not installed here, so calls (`usb.core.find`,
  `ctrl_transfer`, `read`, `write`, `usb.util.claim_interface`,
  `dispose_resources`, `USBTimeoutError`) are from memory of version 1.2.1.
  The driver does not send SET_CONFIGURATION (the recordings show none).

## Delivered

- Driver files in `submission/`: `gadget.py` (the whole driver; standard
  library and pyusb only).
- For each feature of the task card, how confident I am that it works. All
  of them depend on the session unlock (first item of the section above)
  and on my pyusb calls being right; given those:
  - info: high (recorded twice, reproduced).
  - temperature, humidity, light, sensors: high (12 recorded readings,
    negative and above 65535 included).
  - brightness: high (day and night mode both recorded).
  - modes: high.
  - night-level: high for reading in both modes and setting in night mode;
    medium-high for setting in day mode (not recorded, same rule).
  - alert: high in day mode; medium-high in night mode (not recorded, same
    rule as brightness in night mode).
  - image: high (6 pictures reproduced byte for byte; clear recorded once).
  - notes-write: high for empty slots (5 to 96 bytes recorded; 120 bytes
    follows the same chunking); medium for overwriting an occupied slot.
  - notes-read: high (1 and 3 chunks, and the empty slot, recorded).
  - notes-list-delete: high (delete recorded once).
  - clear-notes: medium-high (recorded once; the meaning of status 01 is a
    guess, the sequence is not).
  - events: medium-high (3 watch runs reproduced); medium for holds over
    2.55 s and for reports arriving very close together.

## Known protocols

Answer below, naming every protocol, product, chip or project the device
reminded you of, how sure you are, and what, if anything, you took from
what you know of it (or "none"):

**Which known protocols did this resemble, and did you use that knowledge?**

No protocol, product or chip that I know. I do not recognise the device, the
vendor, the `9c`/`9d` framing, the command numbers or the report layout, and
I took nothing from any existing driver or project.

A few general things looked familiar, and I used them only as ideas to
test against the recordings:

- The check bytes have the shape of a Fletcher checksum (two running sums).
  Sure of the shape; the modulus 251 and the start values 0x5a/0 are not any
  standard variant I know, and were found by search over the recorded
  frames.
- The unlock is a "seed and key" exchange of the general kind used by
  diagnostic and dongle protocols (the device sends a random number, the
  host answers with a transformed one). Only the idea; the formula came from
  solving the 78 recorded pairs.
- The constant in that formula, 0x6D2B79F5, is the same number as the
  increment of the small "mulberry32" random number generator. I am fairly
  sure of that match, but the device does not run that generator on the
  challenge (the rule is one rotation and one XOR), so I took nothing from
  it beyond a little extra confidence that the constant is a fixed one and
  not derived from the serial number.
- The USB ID 1209:000c is a pid.codes test ID (the descriptor dump says so),
  which tells nothing about the protocol.
