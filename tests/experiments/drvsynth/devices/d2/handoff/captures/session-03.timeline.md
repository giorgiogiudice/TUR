# Session 03: Erasing and writing in place

Capture: `session-03.pcapng` (readable form: `session-03.txt`), 102 USB events.
Times are approximate: seconds since the capture started, rounded, and not everything that happened in the room was noted.
Each "did" entry is one run of the gadget's Windows program; "saw" is what it printed.
Entries with a single time are things that happened while the program was running.

- **0 - 1 s**: did: erased 8192 bytes at 0x00030000
  - saw:

    ```text
    erased 8192 bytes at 0x00030000
    ```

- **1 - 2 s**: did: wrote the file cal-c.bin (1000 bytes) at 0x00030000 without erasing first
  - saw:

    ```text
    wrote 1000 bytes at 0x00030000
    ```

- **2 - 3 s**: did: wrote the file cal-d.bin (333 bytes) at 0x00030400
  - saw:

    ```text
    wrote 333 bytes at 0x00030400
    ```

- **2 - 3 s**: did: wrote the file tag-e.bin (200 bytes) at 0x00030521
  - saw:

    ```text
    wrote 200 bytes at 0x00030521
    ```

- **3 - 4 s**: did: read 4096 bytes at 0x00030000
  - saw:

    ```text
    read 4096 bytes at 0x00030000, sha256 8a2f73f30677b2b038db617a100a79590fa40b0461262ea3b97465897bbffd62
    ```

- **4 - 5 s**: did: wrote the file patch-f.bin (16 bytes) over the start of cal-c.bin at 0x00030000, without erasing
  - saw:

    ```text
    wrote 16 bytes at 0x00030000
    ```

- **5 - 6 s**: did: checked 16 bytes at 0x00030000
  - saw:

    ```text
    read 16 bytes at 0x00030000, sha256 ffb02d202e1d659e2c15db1579a93133d3d121de954f3d63e55a7ba21d41a9a5
    ```

- **5 - 6 s**: did: then compared cal-c.bin with the cartridge at 0x00030000
  - saw:

    ```text
    differs at 0x00030000
    ```

