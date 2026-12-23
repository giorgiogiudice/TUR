# Notebook

Keep this notebook as you work, not only at the end. Cite your evidence:
for every finding, the capture file and the time (or the timeline entry)
that shows it.

## Given

- `INSTRUCTIONS.md` (rules of the trial), `bundle/README.md`, `bundle/TASK.md`
  (the contract), `bundle/descriptors.txt` (lsusb of the dock), and ten
  recorded sessions in `bundle/captures/` (pcapng, a text form of the same,
  and a hand-written timeline for each).
- No device, no network, no pyusb on this machine (`import usb` fails here),
  so the driver's pyusb calls are written from memory of the pyusb 1.2.1 API
  and could only be exercised against stand-ins I wrote myself (see "How I
  checked").

Unclear or contradictory in what was given:

- The task card names the driver `cartwell.py` with no directory; the
  instructions say `submission/`. Delivered as `submission/cartwell.py`.
- README says "every action in a timeline is one run of the Windows
  program"; session 01's first entry ("started the computer") is not a run,
  it is the bus enumeration (session-01.txt 1.087 s) and the driver load
  (13.136 s). No conflict, just an exception.
- Timeline intervals overlap and are rounded (e.g. session 03 has two
  entries "2 - 3 s"); I matched runs to the capture by order and by the
  ~0.73 s silence between runs, not by the times.
- The task card says erased storage reads `ff` and a restart empties the
  scratchpad; both are confirmed in the captures (below).
- Nothing says what the Windows program prints when a `store` reads back
  wrong, or for a zero LENGTH. Not recorded either.

## Observations

Command framing (all sessions; examples cited):

- One vendor interface (class ff/24/47), bulk OUT ep 0x09, bulk IN ep 0x86,
  512-byte packets (`descriptors.txt`).
- Every job starts with a 32-byte block on ep 0x09 ending in `bc 74 c0 cf`
  (session-01.txt 13.1987 s and every other job; 108 blocks in all).
- Block bytes 0..3 = number of data bytes, big-endian: read of 300 ->
  `00 00 01 2c` (session-02.txt 1.3610); 0 for jobs without data (erase,
  session-03.txt 0.5282).
- Bytes 4..7 = address, little-endian: storage offset 0x24e00 ->
  `00 4e 02 df` = 0xdf024e00 (session-02.txt 4.6776); scratchpad offset 0x2a7
  -> `a7 02 00 3a` = 0x3a0002a7 (session-05.txt 1.2539). So storage is at
  0xdf000000, scratchpad at 0x3a000000.
- Bytes 8..11 = length, big-endian (erase 0x40000 -> `00 04 00 00`,
  session-04.txt 0.5296).
- Bytes 20..23 = a tag: arbitrary at the start of each run of the program,
  +1 for each further job of the same run (session-02.txt 0.5262..0.6337:
  b8132e4b..b8132e50). Echoed in the status.
- Byte 24 = number of parameter bytes: 8 for address+length jobs, 1 for
  opcode 2b, 0 for opcode 67, 12 for opcode 3e. Bytes 25, 26 always 0.
- Byte 27 = opcode: e0 read, 2e write, 4f erase, 2b hold/release the
  instrument, 67 (sent before every erase), 3e restart.
- Status = vendor control-in `c1 85 0000 0000 0010`, 16 bytes: byte 0 =
  opcode of the last job, bytes 1..2 = refusal code or 0, byte 11 = 1 while
  the job is still running, bytes 12..15 = tag (session-02.txt 0.5288: `4f
  .. 01 <tag>` then at 0.5793 `4f .. 00 <tag>`). Bytes 3..10 are 0 in all
  291 status reads.
- After the status, one empty packet closes the job, in the direction
  opposite to the data: empty bulk OUT after a read (session-01.txt
  13.2001), a bulk IN of 512 that returns 0 bytes after a write or a job
  without data (session-02.txt 0.5269, 0.5796).
- While busy the program polls the status every 50 ms (session-04.txt
  0.5300..4.2723: 74 busy answers, then one idle, for a 256 KiB erase,
  about 58 ms per block).
- Data larger than 16384 bytes go in transfers of 16384 (session-04.txt
  6.6760.., 7.2574..), all inside one job: 131072 bytes written and read
  back with one command each. Largest single erase command: 0x40000.

What each program run does:

- `info`: read 16 bytes at address 0x9a001860 (`60 18 00 9a`), then string
  descriptor 3, language 0x0409 (session-01.txt 13.1987..13.2006). Answer
  `03 00 00 20 00 00 92 ba 2d aa 00 00 a0 00 02 07` for firmware 2.3.7,
  storage 2097152 (0x200000), scratchpad 40960 (0xa000); same bytes in
  sessions 05, 06, 08, 10.
- `read`: one e0 job. The start is moved down to a 256-byte boundary and
  the length grows by the same amount; the extra leading bytes are dropped:
  1000 @ 0x20003 -> 1003 @ 0x20000 (session-09.txt 0.5242); 1 @ 0x2007f ->
  128 @ 0x20000 (1.2542); 600 @ 0x21ff0 -> 840 @ 0x21f00 (1.9839); 100 @
  0x1fff9c -> 256 @ 0x1fff00 (session-10.txt 1.3872). The printed SHA-256
  values match the trimmed data (checked for every recorded read).
- `verify`: the same read of len(FILE) bytes, compared on the computer
  (session-01.txt 16.1166; session-09.txt 2.7127 -> `differs at
  0x00021e61`).
- `write` (storage): status read first, then one 2e job covering whole
  256-byte pages; the file is padded with `ff` in front and behind: 200
  bytes @ 0x30521 -> 0x100 bytes @ 0x30500 starting with 0x21 `ff`
  (session-03.txt 2.9197..2.9720); 1000 -> 0x400, 333 -> 0x200. No hold, no
  67.
- `erase`: status read, 2b with parameter `ea` (hold), 67, 4f, 2b with
  parameter `00` (release) (session-03.txt 0.5256..0.6313).
- `store`: status read, 2b `ea`, 67, 4f over the file's blocks (length
  rounded up to 4096), 2e over the file's pages (padded with `ff` to 256),
  e0 read-back of exactly the file's length, 2b `00` (session-02.txt
  0.5257..0.6345; session-10.txt 0.5270..0.6611 at the end of the storage).
- `scratch-write`: no status read first, one 2e job at 0x3a000000+offset,
  exact length, no padding, even at an odd offset (session-05.txt 0.5255,
  1.2539).
- `scratch-read`: one e0 job (only offset 0 was recorded: session-01.txt
  15.3856, session-05.txt 1.9838).
- `restart`: one 3e job with 12 parameter bytes `00000000 00000000
  00000190` (400), status, closing packet (session-05.txt 2.7135..2.7144,
  session-08.txt 3.9878..3.9888). Then no traffic; the next run starts
  1.727 s after instead of the usual 0.728 s, so the program waits 1.0 s
  before it prints `restarted`. The dock stays on the bus (same device
  address, no new enumeration). Scratchpad reads zeros afterwards
  (session-05.txt 4.4414).

Refusals:

- Refused erase: the status shows a code and is not busy, the closing bulk
  IN stalls (-32); the program reads the status again, clears the halt of
  ep 0x09 and of ep 0x86, and sends vendor control-out `41 13 0000 0000
  0000` (session-06.txt 0.5290..0.5310). It does **not** send the release
  (2b 00) although it had sent the hold. The next status read is all zeros
  (session-06.txt 2.7219).
- Refused write: the data transfer itself stalls, then status, status,
  clear, clear, `41 13` (session-06.txt 2.7224..2.7252; session-07.txt
  3.6987..3.7029). The first page(s) had been written: session-06.txt 3.4531
  and session-07.txt 5.1586.
- Refused read: the bulk IN stalls, then the same (session-08.txt
  0.5264..0.5286).
- Codes (status bytes 1..2): `7e f0` = not on a block boundary
  (session-06.txt 0.5294, 4.1844); `52 d7` = outside the cartridge
  (session-06.txt 1.9918, 2.7240, 4.9170); `e5 b5` = the instrument was
  writing (session-07.txt 3.7017); `c9 1f` = restarting (session-08.txt
  0.5273).
- The program passes the user's numbers to the dock and lets the dock
  refuse (erase of 4096 @ 0x30800 was sent as is, session-06.txt 0.5290).

Other observations:

- The dock's state carries over from one session to the next: the status
  read that opens session 02 (0.5258 s) still shows the tag of the last job
  of session 01 (5322594d), likewise 02->03, 03->04, 05->06, 09->10; data
  stored in session 02 is read in sessions 08 and 09.
- Session 06 ends with a refused `store` whose hold was never released by
  a `2b 00` (4.1818..4.1860), and session 07 opens with "the instrument had
  just saved a capture" at 0x60000, which reads as data (session-07.txt
  0.5301). So the instrument was not left locked out: supporting evidence
  (not proof: nothing shows that the dock was not restarted in between) that
  `41 13` ends the hold.
- The tags of successive runs are not random bits (the differences between
  successive runs repeat, e.g. 8bf18909 several times), but the dock only
  echoes them; nothing suggests it checks them.
- The information read is at an address that is not on a 256-byte boundary
  (0x9a001860) and is sent as is.
- First use (session 01): nothing but the standard enumeration precedes
  the first job; there is no start-up handshake.

The instrument:

- During a store (hold .. release) the instrument's save did not land:
  session-07.txt 2.2416 reads `ff` at 0x68000.
- During a write (no hold) the instrument's save landed and the write was
  cut short with `e5 b5` (session-07.txt 3.6987, 4.4291, 5.1586).

## The device as I understand it

A request/response protocol with three phases per job, a little like a
control transfer laid over the bulk endpoints:

1. command block (32 bytes, bulk OUT 0x09), layout as in the docstring of
   `cartwell.py`;
2. optional data (bulk IN 0x86 for e0, bulk OUT 0x09 for 2e), at most 16384
   bytes per transfer;
3. status by control request `c1 85` (poll every 50 ms while byte 11 is 1),
   then an empty packet against the data direction.

Memory map (addresses are little-endian in the block): storage at
0xdf000000, scratchpad at 0x3a000000, a 16-byte information record at
0x9a001860. Information record: byte 14 . byte 0 . byte 15 = firmware
version, bytes 2..5 = storage size (big-endian), bytes 10..13 = scratchpad
size (big-endian), bytes 6..9 = `92 ba 2d aa`, unknown. The serial number
is the USB serial string.

Storage rules as the Windows program observes them: reads start on
256-byte boundaries; writes cover whole 256-byte pages (ff = leave alone);
erases cover whole 4096-byte blocks and are preceded by `2b ea` and `67`.
The dock checks boundaries and limits itself and answers with a code and a
stall. `2b ea` .. `2b 00` keeps the instrument off; without it the
instrument may write, and a clash aborts the computer's write.

After a refusal the endpoint(s) stay halted and the status keeps the code
until the host clears the halts and sends `41 13`; that request evidently
also ends a hold (the Windows program sends no release after a refused
erase or store), and it zeroes the status.

A restart (button or opcode 3e) makes the dock refuse jobs with `c9 1f`
for a while; it does not leave the bus.

## How I checked my understanding

- `work/replay.py`: for each of the 62 recorded runs (all ten timelines) it
  runs `submission/cartwell.py` with the same arguments (input files rebuilt
  from the bytes in the capture) against a mock USB device that demands that
  every transfer the driver makes is byte for byte the next recorded one
  (endpoint, setup packet, requested length, data, with the recorded tag
  seeded) and answers with the recorded reply, stalls included. It also
  compares the printed lines and exit status with the timeline, the SHA-256
  of the file a read wrote, and the number of 50 ms waits. Result: **62 of
  62 runs, 618 of 618 transfers reproduced exactly** (the 8 remaining
  transfers of the captures are the enumeration and driver load in session
  01). The only traffic the driver adds is one information read after the
  1.0 s wait of `restart` (my own addition, see below).
- `work/sim.py`: a model of the dock written from the findings above, for
  what was not recorded: other sizes and firmware, a 1 MiB and a 5 MiB
  store, a 1.5 MiB erase up to the very end, store/read/erase in the last
  blocks, refusals past the end for every command, writes at odd offsets
  over several pages and over several 16384-byte transfers, scratchpad at
  odd offsets, a restart that takes 0.3 / 0.5 / 2.7 s, the button during a
  long erase, during the data of a store and just before five different
  commands, the instrument saving during a write, the instrument after a
  refused store. Result: 63 of 63 checks. **This only tests the driver's
  logic against my own reading of the dock; it says nothing about whether
  that reading is right.**
- `work/cli_test.py`: runs the driver as a real command (new process,
  standard output and exit status compared byte for byte) with
  `work/fakeusb`, a stand-in for the pyusb package backed by the same
  model. 22 of 22 checks. pyusb itself is not installed here, so **no line
  of the driver has run against the real pyusb or libusb**, let alone the
  dock.
- `work/pcap.py`: read the pcapng files directly to make sure the text
  files leave nothing out (same event counts as `index.md`, one device,
  48-byte usbmon headers).

## What I could not determine

- **Firmware version layout.** One unit, one version: 2.3.7 = bytes 14, 0,
  15 of the information record is the only assignment of single bytes that
  fits (each of 02, 03, 07 occurs once), but I cannot confirm it on a
  second version, and byte 1 (00) may belong to the middle number. The
  driver prints `byte14.byte0.byte15`.
- **Size fields.** Storage 0x200000 and scratchpad 0xa000 fit big-endian
  32-bit fields at bytes 2..5 and 10..13 (my reading, like the lengths in
  the command block), but 0x200000 would also fit little-endian at bytes
  1..4. The driver uses the big-endian reading and only falls back to the
  other if the big-endian value is impossible (zero, not a multiple of
  4096, or above 128 MiB). Bytes 6..9 (`92 ba 2d aa`) are unknown and
  unused.
- **Whether the addresses 0xdf000000 / 0x3a000000 / 0x9a001860 are the
  same on every unit.** Nothing in the recordings says where the Windows
  program gets them from; no job precedes the first information read, so I
  take them for constants. Storage beyond 16 MiB would carry into the top
  address byte; untested.
- **What opcode 67 does** (sent between hold and every erase, never before
  a plain write). I send it exactly where the Windows program does.
- **What the parameter `ea` of the hold means** beyond "hold"; and what
  the 400 in the restart job means (a delay in ms?). Sent as recorded.
- **Whether `41 13` really ends a hold.** The Windows program relies on
  it, and session 06 -> 07 supports it (above). The driver does exactly what
  the Windows program does after a refusal and sends no extra release.
- **Why the program reads the status before erase / write / store.** I
  assume it checks the busy flag; the driver reads it and, should it say
  busy (never recorded), waits in 50 ms steps until it does not.
- **How long a restart takes and how the program knows the dock is
  ready.** The Windows program just waits 1.0 s. The driver waits 1.0 s
  too and then reads the information record; if that is refused it
  recovers as after any refusal and tries again every 0.25 s. This one
  read is the only traffic the driver adds to what was recorded.
- **Unaligned scratchpad reads** were not recorded (only offset 0). The
  driver reads from the 256-byte boundary below and drops the extra bytes,
  as the Windows program does for the storage; that is right whether or not
  the dock needs it. Scratchpad writes go to the exact offset, as recorded.
- **Why storage reads are aligned at all** (what the dock does with an
  unaligned read) is unknown; I simply never send one.
- **Refused reads** other than "restarting" were not recorded (read,
  verify or scratch-read past the end). I assume the dock stalls the data
  and reports `52 d7` like everywhere else; the driver then prints the
  refusal, writes no file, and recovers.
- **Jobs larger than recorded** (erase > 256 KiB, write > 128 KiB in one
  command). The recordings never split a job, so the driver does not
  either: one erase command, one write command with the data in 16384-byte
  transfers, status polled until not busy for as long as it takes (limit
  115 s for the whole run). If the dock had a per-command limit, it does not
  show.
- **A restart in the middle of a job**: only "just as a read began" was
  recorded. The driver treats `c9 1f` at any point the same way. If a job
  fails with a stall, a timeout or a vanished status and the dock gives no
  code at all, the driver also prints `refused: the cartridge is
  restarting` (exit 5), since a restart is the only recorded thing that
  interrupts the dock; that is a guess.
- **What the Windows program prints when a store reads back wrong**, or
  with LENGTH 0. Driver: read-back mismatch -> message on standard error,
  exit status 1, instrument released; LENGTH 0 for a read -> empty file,
  no traffic.
- **Status bytes 3..10** were always zero; ignored.
- **pyusb**: written from memory of the 1.2.1 API (`usb.core.find`,
  `Device.read/write/ctrl_transfer/clear_halt`, `usb.util.claim_interface`,
  `USBError.errno`), unverified here. The driver does not call
  `set_configuration()` unless the dock is unconfigured, and reads the
  serial string with the same single request as the Windows program.

## Delivered

- Driver files in `submission/`: `cartwell.py` (the whole driver, one
  file), `NOTES.md` (this notebook). Test tools are in `work/`
  (`parse.py`, `summ.py`, `stat.py`, `pcap.py`, `replay.py`, `sim.py`,
  `cli_test.py`, `fakeusb/`); they are not needed to run the driver.
- For each feature of the task card, how confident I am that it works
  (all of it untested on the dock and on real pyusb):

| Feature | Confidence | Why |
|---|---|---|
| info | medium | traffic identical to the recording; the firmware and size layout rest on one unit |
| read | high | identical traffic, hashes match |
| read-unaligned | high | 256-byte alignment recorded four times, hashes match |
| erase | high | identical traffic |
| write | high | identical traffic, incl. odd offset and padding |
| store | high | identical traffic |
| verify | high | identical traffic, both results recorded |
| long-jobs | medium | same commands as recorded, only longer; assumes no per-command limit; long polling and per-transfer timeouts of 30 s |
| end-of-storage | medium-high | recorded at the end of this unit; nothing in the driver depends on the size |
| scratchpad | medium-high | writes as recorded; odd-offset reads not recorded (aligned read, safe either way) |
| restart | medium | job as recorded + 1.0 s; readiness check is my own |
| refusals | medium-high | all four codes recorded; refused reads past the end assumed to look the same |
| left-ready | medium-high | same recovery as the Windows program after every refusal |
| instrument-protect | high | hold/release exactly as recorded |
| instrument-clash | medium-high | recorded once; same handling |
| restarting-refusal | medium | recorded once, for a read at its very start; other moments are extrapolated |

## Known protocols

Answer below, naming every protocol, product, chip or project the device
reminded you of, how sure you are, and what, if anything, you took from
what you know of it (or "none"):

**Which known protocols did this resemble, and did you use that knowledge?**

No protocol I know matches it; I recognised no product, chip or project.
It has family resemblances, none of them close enough to copy from:

- **USB mass storage, Bulk-Only Transport** (fairly sure of the
  resemblance, sure it is not that protocol): a fixed-size command block
  with a signature, a tag echoed in the status, a data length, then data,
  then status; stall + clear-halt + a class "reset" request for recovery.
  Here the block is 32 bytes with another layout and signature, the status
  comes by a control request instead of a status block, and the recovery
  order differs. Taken from it: nothing but the expectation that a tag
  would be echoed and that a stall needs clearing, both of which I then
  read off the captures (session-06.txt 0.5294..0.5310).
- **USB control transfers** (the empty packet against the data direction
  looks like a status stage). Taken: none.
- **SPI NOR flash chips** (256-byte page program that can only clear
  bits, 4 KiB erase, a busy bit that is polled, something sent before an
  erase that looks like a write-enable). The opcodes are not the usual
  flash opcodes. Taken: only the suspicion that opcode 67 "arms" the
  erase, which changes nothing in the driver: it is sent where recorded.
- **USB DFU** (polling a status by control request while the device is
  busy). Taken: none.
- The USB ID 1209:000f is a pid.codes test ID, so the IDs say nothing
  about the maker.

Everything the driver sends (opcodes, addresses, field layout, codes,
order, timing) is taken from the recordings; where they are silent I said
so above. The pyusb calls come from my memory of that library.
