# Session 04: Big jobs

Capture: `session-04.pcapng` (readable form: `session-04.txt`), 436 USB events.
Times are approximate: seconds since the capture started, rounded, and not everything that happened in the room was noted.
Each "did" entry is one run of the gadget's Windows program; "saw" is what it printed.
Entries with a single time are things that happened while the program was running.

- **0 - 5 s**: did: erased 262144 bytes (256 KiB) at 0x00080000
  - saw:

    ```text
    erased 262144 bytes at 0x00080000
    ```

- **4 - 8 s**: did: next, saved the file bulk-g.bin (131072 bytes) at 0x000c0000
  - saw:

    ```text
    stored 131072 bytes at 0x000c0000
    ```

- **7 - 8 s**: did: read 131072 bytes at 0x000c0000
  - saw:

    ```text
    read 131072 bytes at 0x000c0000, sha256 3e24f4c3dba8a66488a00ab7d407db912089722979182cd10c05339692aeba7d
    ```

- **8 - 9 s**: did: compared bulk-g.bin with the cartridge at 0x000c0000
  - saw:

    ```text
    match
    ```

- **9 - 11 s**: did: erased 98304 bytes at 0x00100000
  - saw:

    ```text
    erased 98304 bytes at 0x00100000
    ```

