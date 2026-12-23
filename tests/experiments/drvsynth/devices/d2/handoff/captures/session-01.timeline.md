# Session 01: First use

Capture: `session-01.pcapng` (readable form: `session-01.txt`), 58 USB events.
Times are approximate: seconds since the capture started, rounded, and not everything that happened in the room was noted.
Each "did" entry is one run of the gadget's Windows program; "saw" is what it printed.
Entries with a single time are things that happened while the program was running.

- **0 - 13 s**: did: started the computer with the gadget plugged in
  - saw: nothing (no output)
- **12 - 14 s**: did: looked up the cartridge information
  - saw:

    ```text
    firmware 2.3.7
    serial CW2-5E19A4
    storage 2097152
    scratchpad 40960
    ```

- **13 - 14 s**: did: checked the first 4096 bytes of the storage (old captures from the instrument)
  - saw:

    ```text
    read 4096 bytes at 0x00000000, sha256 6d14ce9aa659a8225e3d581ab0a3247b3e1613f072bd4ccce1e4ceea63e8834a
    ```

- **14 - 15 s**: did: next, checked 3000 bytes at 0x00040000 (the capture file run-17.dat, 3000 bytes)
  - saw:

    ```text
    read 3000 bytes at 0x00040000, sha256 3114520aded3c6caa8d55f21e05d6979a017cbd9574872d4151dda03a45a7a2f
    ```

- **15 - 16 s**: did: read 64 bytes of the scratchpad at 0
  - saw:

    ```text
    scratchpad: read 64 bytes at 0x00000000, sha256 f5a5fd42d16a20302798ef6ed309979b43003d2320d9f0e8ea9831a92759fb4b
    ```

- **16 - 17 s**: did: compared run-17.dat (3000 bytes) with the cartridge at 0x00040000
  - saw:

    ```text
    match
    ```

