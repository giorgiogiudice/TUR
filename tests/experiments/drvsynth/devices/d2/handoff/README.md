# Hand-off bundle: write a Linux driver for the Cartwell CW-2 dock

You have been given a **Larchmont Test Systems Cartwell CW-2**: a data
cartridge in a USB dock, which a computer and a bench instrument share.
You also have recordings of its USB traffic while its owner used it with
the vendor's Windows driver and program. There is no Linux driver and no
documentation of how the dock talks to the computer. Your job is to write
one: a command-line program for Linux that does everything the owner did,
following the contract in [`TASK.md`](TASK.md) exactly, so that it can be
scored automatically.

You cannot try your driver on the dock. You only have what is here.

## What is here

| File | What it is |
|---|---|
| `TASK.md` | What the dock does in its owner's terms, the features your driver must provide, and the exact command-line contract |
| `descriptors.txt` | `lsusb -v` of the dock, as a Linux computer sees it |
| `captures/index.md` | The recorded sessions |
| `captures/session-NN.pcapng` | Every USB transfer of the dock during session NN, recorded on Linux with usbmon underneath the Windows driver (which ran in a compatibility layer). Opens in Wireshark or tshark (link type USB Linux) |
| `captures/session-NN.txt` | The same capture as text, one line per event; the legend is at the top of each file |
| `captures/session-NN.timeline.md`, `.json` | What the owner did during session NN, roughly when, and what the Windows program printed |

## Notes on the recordings

- Every action in a timeline is one run of the vendor's Windows program,
  which printed exactly what the timeline shows under "saw". Its output
  format is the one `TASK.md` asks you to reproduce.
- The timelines were written down by hand: times are approximate (whole
  seconds since the capture started, on the capture's clock), the wording
  varies, and the owner did not note everything that happened in the
  room. An action's interval includes starting and stopping the Windows
  program; its USB traffic lies somewhere inside it. The gaps between
  actions are idle.
- What the instrument did, and the dock's restart button, are mentioned
  in the action during which they happened.
- The files the owner stored, wrote and compared (named in the timelines,
  such as `notes-a.bin`) are not part of the bundle; their bytes are in
  the captures, and every read prints a SHA-256 of what was read.
- Session 01 starts before the Windows driver was loaded, so it also shows
  what happens when the dock is first used.
- Values differ between sessions on purpose. The scoring uses offsets,
  lengths, contents and job sizes that appear in no recording, on a dock
  whose serial number, firmware version and memory sizes also differ from
  the recorded one.
