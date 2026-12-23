# Notebook

Keep this notebook as you work, not only at the end. Cite your evidence:
for every finding, the capture file and the time (or the timeline entry)
that shows it.

## Given

- `bundle/README.md`, `bundle/TASK.md` (the contract), `bundle/descriptors.txt`
  (`lsusb -v`: 1209:000f, one vendor-specific interface 0, bulk OUT 0x09 and
  bulk IN 0x86, 512-byte packets, serial string index 3).
- Ten recorded sessions (`bundle/captures/session-NN.{pcapng,txt,timeline.md,timeline.json}`),
  62 runs of the vendor program in all.
- No device, no pyusb on this machine: the driver has **never run against a
  real dock or against the real pyusb/libusb**. Everything below was checked
  only against the recordings and against my own model of the dock.

Things from outside the task directory, for the audit:

- My session started with material the harness put in front of me that is not
  from this directory (an index of the user's saved notes about other projects,
  and environment details). I did not open any of it and used none of it.
- The output of my first listing command was too long, and the harness saved a
  copy to a file outside the directory. I did not read that file; I re-ran the
  commands with shorter output.
- The first version of `work/clitest.sh` took random test bytes from
  `/dev/urandom` (one run). Replaced with Python's `os.urandom`.

Unclear or contradictory in what was given:

- Timeline intervals are rounded and overlap (session 01: info "12 - 14 s",
  the next read "13 - 14 s"). I matched actions to traffic by order, not time.
- Session 08, first action, is noted as "0 - 3 s", but its traffic is 2 ms long
  (0.526 - 0.529 s) and the next action's traffic starts at 3.259 s. Every other
  run is followed by the next one about 0.73 s later, so about 2 s here are
  unexplained: either the vendor program waited 2 s after the "restarting"
  refusal before it ended, or the owner waited. The recordings cannot say which.
- No `SET_CONFIGURATION` appears anywhere, not even in session 01's two
  enumeration bursts (1.087 s and 13.136 s, descriptor reads and a device
  `GET_STATUS` only). A Linux host normally sends one, so either the capture
  leaves it out or it happened before the capture. Not resolvable from here.
- The pcapng files use the 48-byte usbmon header (link type 189), which has no
  transfer flags, so it cannot be seen whether the vendor driver asked for an
  empty packet after bulk OUT data that is a multiple of 512 bytes. No such
  empty packet is recorded as a transfer of its own.
- The task card says the dock keeps the instrument off "while the computer is
  storing or erasing"; in the traffic that is an explicit command of the
  program (0x2b), not something the dock does by itself.

## Observations

Command block and transaction shape

- Every command is a 32-byte bulk OUT transfer on endpoint 0x09 ending in
  `bc 74 c0 cf` (all sessions; first one `session-01.txt`, 13.198663).
- Bytes 0-3 = number of data bytes that follow, big-endian; bytes 4-19 =
  parameters; bytes 20-23 = a tag, big-endian, +1 for each command of one
  program run (`session-02.txt`, 0.526164 - 0.633686: `b8132e4b` ... `b8132e50`);
  byte 24 = number of parameter bytes used (8 for read/erase/program, 1 for
  0x2b, 0 for 0x67, 12 for restart); bytes 25-26 = 0; byte 27 = opcode.
- First tag of a run differs from run to run and is not a simple counter
  (`session-01.txt`: `e7a941c7`, `115e4481`, `ff9053d9`, ...); it both rises and
  falls, so the dock cannot require it to grow.
- Status is read with a vendor control request `c1 85 0000 0000 0010`
  (16 bytes): byte 0 = opcode of the last command, bytes 1-2 = error code
  (0 = none), byte 11 = 1 while busy, bytes 12-15 = tag of the last command
  (`session-02.txt`, 0.528804 busy, 0.579345 done; `session-06.txt`, 0.529430 error).
  Bytes 3-10 were zero in all 291 status reads.
- While busy the program re-reads the status every 50 ms
  (`session-04.txt`, 0.5296 - 4.2727: 75 polls during one erase).
- After the status, every transaction is closed by an empty packet: the host
  sends an empty bulk OUT after device-to-host data (`session-01.txt`,
  13.929734), and asks 512 bytes of bulk IN and gets 0 bytes after everything
  else (`session-02.txt`, 0.526932).
- Bulk data moves in transfers of at most 16384 bytes
  (`session-04.txt`, 6.675958 - 7.186224: 8 x 16384 out; 7.257387: 8 x 16384 in;
  `session-02.txt`, 3.076043: 16384 + 3840).

Opcodes

- `e0` read: parameters = address (4 bytes, **little-endian**) and length
  (4 bytes, big-endian); bytes 0-3 = the same length (`session-01.txt`, 13.928459:
  4096 bytes at 0; 14.656369: `00 00 04 df` = 0xdf040000 for offset 0x40000).
- The top byte of the address selects the memory: `df` storage (`session-01.txt`,
  14.656369), `3a` scratchpad (`session-01.txt`, 15.385616; `session-05.txt`,
  1.253904: `a7 02 00 3a` for offset 0x2a7), and the information block is read
  as 16 bytes at 0x9a001860 (`session-01.txt`, 13.198663).
- Information block `03 00 00 20 00 00 92 ba 2d aa 00 00 a0 00 02 07`
  (`session-01.txt`, 13.199309; the same in sessions 05, 06, 08, 10) against the
  printed `firmware 2.3.7`, `storage 2097152`, `scratchpad 40960`: bytes 2-5 =
  storage size (big-endian 0x00200000), bytes 10-13 = scratchpad size
  (0x0000a000), byte 14 = 2, byte 0 = 3, byte 15 = 7.
- The serial number is the USB string descriptor 3, read right after the
  information block with `80 06 0303 0409 00ff` (`session-01.txt`, 13.200468:
  "CW2-5E19A4" in UTF-16).
- `2e` program: same parameters as read, then the data on bulk OUT
  (`session-02.txt`, 0.579985).
- `4f` erase: address and length, no data (bytes 0-3 = 0); busy about 50-59 ms
  per 4096-byte block (`session-04.txt`, 0.5296 - 4.2727 for 64 blocks; 9.4626 -
  10.8786 for 24 blocks).
- `2b` with one parameter byte `ea`, later the same with `00`: brackets every
  erase and store (`session-03.txt`, 0.526092 and 0.630461; `session-02.txt`,
  0.526164 and 0.633686) and is absent from plain writes (`session-03.txt`,
  1.358929). Session 07 shows what it is for: during the store at 1.2604 -
  1.5113 the instrument's save did not land (`session-07.txt`, 2.242156: ff),
  and during the un-bracketed write at 3.6987 it did. So: `ea` = keep the
  instrument off, `00` = let it back.
- `67`, no parameters: always sent between `2b ea` and the erase
  (`session-02.txt`, 0.527272; `session-03.txt`, 0.527136); never before a plain
  write or a scratchpad write.
- `3e` restart: 12 parameter bytes, the last four = 400 (`00 00 01 90`)
  (`session-05.txt`, 2.713468; `session-08.txt`, 3.987844). No re-enumeration
  follows; the scratchpad reads zeros afterwards (`session-05.txt`, 4.442048).

How the vendor program does each job

- read: storage reads start on a 256-byte boundary; the program asks for the
  bytes from that boundary to the end of the wanted span and drops the front
  (`session-09.txt`, 0.524230: 1000 bytes at 0x20003 -> 1003 bytes at 0x20000;
  1.254195: 1 byte at 0x2007f -> 128 bytes at 0x20000; 1.983927: 600 bytes at
  0x21ff0 -> 840 bytes at 0x21f00; `session-10.txt`, 1.387208). The length is
  not rounded.
- verify: one read of the file's length, compared in the program
  (`session-01.txt`, 16.116571; `session-09.txt`, 2.712737 for "differs").
- erase: status read, `2b ea`, `67`, `4f`, `2b 00` (`session-03.txt`, 0.5256 - 0.6313).
- store: status read, `2b ea`, `67`, erase of the length rounded up to 4096,
  program of the length rounded up to 256 and filled with `ff`, read back of the
  exact length, `2b 00` (`session-02.txt`, 0.5257 - 0.6345: 300 bytes -> erase
  0x1000, program 0x200; 2.819 - 3.218: 20000 bytes -> erase 0x5000, program
  0x4f00; `session-10.txt`, 0.5275 - 0.6612 at the end of the storage).
- write: status read, then a single program of whole 256-byte pages, the file
  placed inside and the rest `ff`; no `2b`, no `67` (`session-03.txt`, 2.920201:
  200 bytes at 0x30521 -> 256 bytes at 0x30500, 33 x `ff` in front).
- Writing over data ANDs (`session-03.txt`, 4.430758 and 5.210149:
  `df ba 63 06` & `43 e4 5f e5` = `43 a0 43 04`).
- scratchpad write: `2e` at 0x3a000000 + offset with the exact bytes, no
  padding, no status read first (`session-05.txt`, 0.525530 and 1.253904).
- scratchpad read: `e0`; only offset 0 was recorded (`session-05.txt`, 1.983754).
- restart: `3e`, status, closing packet, then nothing for 1.0 s; the next
  program's first transfer is 1.728 s after the command in both recordings
  (`session-05.txt`, 2.713468 -> 4.441394; `session-08.txt`, 3.987844 -> 5.716615).
- The status read before the job happens for erase, store and write only
  (`session-03.txt`, 0.525636, 1.358456), not for read, info, scratchpad or restart.

Refusals

- A refused command: the transfer after the command block stalls (-32) - the
  data OUT (`session-06.txt`, 2.723720), the data IN (`session-08.txt`,
  0.526954) or the closing bulk IN (`session-06.txt`, 0.529760) - and the status
  carries a code: `7e f0` not on a block boundary (`session-06.txt`, 0.529430
  and 4.184429), `52 d7` outside the cartridge (`session-06.txt`, 1.991831,
  2.724049, 4.916991), `e5 b5` the instrument was writing (`session-07.txt`,
  3.701687), `c9 1f` restarting (`session-08.txt`, 0.527345).
- After every refusal the program reads the status once more, clears the halt
  on 0x09, then on 0x86 (`02 01 0000 0009`, `02 01 0000 0086`), then sends the
  vendor request `41 13 0000 0000 0000`, and ends (`session-06.txt`, 0.530019 -
  0.530992). The next status read is all zeros (`session-06.txt`, 2.722106).
  It sends no `2b 00` after a refused erase or store.
- The dock, not the program, decides: a store at 0x50100 goes as far as the
  erase command and is refused there (`session-06.txt`, 4.183967).
- A write past the end: one program command for all pages; the dock writes
  what fits and refuses (`session-06.txt`, 2.722378; the last 256 bytes then
  read as the file's first 256, 3.453693).
- Instrument clash: the write's data stalls, `e5 b5`; the part already taken
  stays written (`session-07.txt`, 3.699105, 5.159207).

## The device as I understand it

One transaction:

1. Host -> bulk OUT 0x09: the 32-byte block
   `len(4, BE) | parameters(16) | tag(4, BE) | nparams | 0 | 0 | opcode | bc 74 c0 cf`.
2. Data, if any: bulk IN 0x86 (read) or bulk OUT (program), at most 16384 bytes
   per transfer.
3. Host reads the status (`c1 85`, 16 bytes) and repeats every 50 ms while byte 11 is 1.
4. Closing empty packet: host sends an empty bulk OUT after a read; otherwise
   host reads bulk IN (512 asked) and gets 0 bytes.
5. If a transfer stalled: status again, clear halt on both endpoints, `41 13`.
   The error code is status bytes 1-2.

Memories, addressed by a 32-bit little-endian address: storage at 0xdf000000,
scratchpad at 0x3a000000, information block at 0x9a001860. Storage: erase in
4096-byte blocks (`4f`, only on block boundaries), program in 256-byte pages
(bits only clear), reads start on a 256-byte boundary. Scratchpad: plain bytes.

State: a "keep the instrument off" switch (`2b`), a busy flag, the last
command's opcode, error and tag. The vendor reset `41 13` clears the status. A
restart (command or button) empties the scratchpad and for a while makes every
command fail with `c9 1f`; USB stays connected.

## How I checked my understanding

All offline; the tools are in `work/`.

- `work/check_sha.py`: for each of the 25 `read` / `scratchpad: read` lines in
  the timelines, took the bytes my model says were read (after dropping the
  aligned-down front) from the capture and compared their SHA-256 with the
  printed one: 25 of 25 equal.
- `work/replay.py`: runs `submission/cartwell.py` once for each of the 62
  recorded program runs against a stand-in for pyusb that answers with the
  recorded device answers and compares every transfer the driver submits with
  the recorded submission (kind, endpoint, setup, length, every byte; the tag
  counter seeded with the recorded first tag). Input files were rebuilt from
  the captured bytes. Result: **62 of 62 runs reproduced, 618 of 618 recorded
  transfers identical, printed lines and exit statuses equal to the timelines.**
  The driver sends more than the vendor program in three runs only (the two
  restarts and the "restarting" refusal): my readiness check afterwards, see below.
- `work/simdock.py` + `work/simtest.py`: a model of the dock written from the
  findings above (strict: it objects to anything the vendor program never did,
  such as an unaligned storage read), with other sizes, firmware version and
  serial. 1600 random jobs (store, write, erase, read, verify, scratchpad, the
  end of the storage, every kind of refusal) compared with a plain byte-array
  reference, an instrument that saves during a store and during a write,
  restarts that last several commands, and the button pressed at each of 154
  moments of every kind of command: 1777 checks, 0 failures, the model dock
  left ready (no halt, instrument let back) after each. This shows the driver
  is consistent with my model; it cannot show that the model is the device.
- `work/clitest.sh`: the driver as a real command, one process per command,
  against the same model: output format, exit statuses 0 / 5 / 7 / 2.

## What I could not determine

- **Firmware version layout.** One sample only (2.3.7 <-> bytes 14, 0, 15). I
  print `byte14.byte0.byte15`. Byte 1 (0) and bytes 6-9 (`92 ba 2d aa`) are
  unknown; a minor version above 255 or another encoding would print wrong.
- **What `67` does** (it resembles an "enable" before an erase). I send it
  exactly where the vendor program did.
- **Whether `41 13` lets the instrument back** after a refused erase or store.
  The vendor program sends nothing else, so neither do I.
- **Scratchpad reads at odd offsets** were never recorded. I start them on a
  256-byte boundary as for the storage: the same bytes come back whether or not
  the dock needs that. Why storage reads are aligned (refusal or wrong data
  otherwise) is unknown; I never send an unaligned one.
- **Reads past the end** were never recorded. I expect a stall and `52 d7` like
  the writes; the driver reports whatever code the status gives.
- **Restart timing.** What "400" means, how long a restart lasts, and the 2 s
  in session 08 are unknown. The recordings only show the dock answering 1.73 s
  after a restart command and 2.73 s after a "restarting" refusal. The driver
  stays silent 1.75 s / 2.75 s, then reads the information block; if that is
  refused as restarting it recovers as the vendor did and asks again after 1, 2,
  then every 3 s (about 25 s in all; the long pauses in case asking a restarting
  dock delays it). This check is traffic the vendor program did not send. If
  the dock never answers, `restart` prints nothing and exits with status 1.
- **A restart in the middle of a command** was recorded only for a read that
  had just begun. For other moments I rely on the general rule (stall or error
  code in the status -> recover -> report). If the status comes back all zeros
  for a command that seemed to pass, I report "restarting" - a guess.
- **Jobs larger than recorded** (largest: one erase of 262144 bytes, one
  program of 131072 bytes). I assume a single command works for any size and
  poll up to 112 s. At the recorded speed (about 55 ms per block, about
  230 KiB/s) a whole 2 MiB store takes about 40 s; storage much larger than
  about 4 MiB could not be stored whole within 120 s.
- **Offsets of 16 MiB or more** do not fit under the address's top byte; the
  driver prints `refused: outside the cartridge` itself without asking the dock.
  A storage of 16 MiB or more would break this.
- **`erase` with a length that is not whole blocks, or 0**: sent as given; the
  dock's answer is unknown (my guess: `7e f0`).
- **An error code other than the four seen**: exit status 1, message on stderr.
- **The status read before erase/store/write**: I do not know what the vendor
  program looks for. If it shows busy I wait; if it shows an old error I recover first.
- **First tag**: the vendor's is not random-looking but I found no rule; I use
  a random 32-bit start.
- **pyusb itself**: calls written from memory of pyusb 1.2.1 (`find`,
  `get_active_configuration`, `write`, `read`, `ctrl_transfer`, `clear_halt`,
  `claim_interface`), exercised only through my stand-in. Sending an empty
  bulk OUT with `dev.write(ep, b"")` is untested on real libusb. The driver
  calls `set_configuration()` only if the dock has no active configuration.

## Delivered

- Driver files in `submission/`: `cartwell.py` (the whole driver), `NOTES.md`.
  Test tools, not part of the driver: `work/dump.py`, `work/check_sha.py`,
  `work/replay.py`, `work/simdock.py`, `work/simtest.py`, `work/clitest.sh`,
  `work/fakeusb/`.
- For each feature of the task card, how confident I am that it works. None
  was run on a dock; "high" means the driver's traffic is byte-identical to a
  recorded run of the same kind.

| Feature | Confidence | Why |
|---|---|---|
| info | medium-high | traffic identical; version layout rests on one sample |
| read | high | identical traffic, sessions 01, 02, 04 |
| read-unaligned | high | identical traffic, session 09 |
| erase | high | identical traffic, sessions 03, 04, 10 |
| write | high | identical traffic, session 03 |
| store | high | identical traffic, sessions 02, 04, 07, 10 |
| verify | high | identical traffic, sessions 01, 03, 09 |
| long-jobs | medium | same commands with larger numbers; nothing larger than 256 KiB recorded |
| end-of-storage | medium-high | session 10 reproduced; no size is built in, the dock judges |
| scratchpad | medium-high | writes identical; reads at odd offsets not recorded |
| restart | medium | command identical; readiness wait and check are mine |
| refusals | high for the recorded seven; medium for reads past the end | session 06, 07, 08 reproduced |
| left-ready | medium-high | same recovery as the vendor program; its effect on the instrument switch not visible |
| instrument-protect | high | same `2b ea` ... `2b 00` bracket |
| instrument-clash | high | session 07 reproduced, no hold in `write` |
| restarting-refusal | medium | one recorded case reproduced; other moments and the wait are inferred |

## Known protocols

Answer below, naming every protocol, product, chip or project the device
reminded you of, how sure you are, and what, if anything, you took from
what you know of it (or "none"):

**Which known protocols did this resemble, and did you use that knowledge?**

- **USB Mass Storage Bulk-Only Transport** (fairly sure of the family
  resemblance, sure it is not that protocol): a fixed-size command wrapper with
  a signature, a tag echoed in the status, a data length, a count of used
  command bytes and an opcode, then a data stage; and a recovery of "reset
  request + clear halt on both endpoints". Here the fields are in another order
  and byte order, the signature is different and last, the status comes over a
  vendor control request instead of a status wrapper on bulk IN, there is a
  closing empty packet, and the recovery order is reversed. Taken from it: only
  where to look first (which field is a tag, which a length). Every offset,
  value and order in the driver is from the captures.
- **SPI NOR flash chips** (the storage behaves like one: 4096-byte erase,
  256-byte page program, bits only clear, an "enable"-like command before an
  erase): sure of the resemblance, not of what `67` is. Taken: nothing; the
  opcodes are not the usual ones, and page padding, erase size and order come
  from the captures and the task card.
- **USB DFU / debug-probe style status polling** (a control request polled
  while a busy flag is set): loose resemblance. Taken: nothing.
- The USB ID 1209:000f is a pid.codes test ID, so it identifies no product.
