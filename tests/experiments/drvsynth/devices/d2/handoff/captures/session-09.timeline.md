# Session 09: Reading odd pieces

Capture: `session-09.pcapng` (readable form: `session-09.txt`), 42 USB events.
Times are approximate: seconds since the capture started, rounded, and not everything that happened in the room was noted.
Each "did" entry is one run of the gadget's Windows program; "saw" is what it printed.
Entries with a single time are things that happened while the program was running.

- **0 - 1 s**: did: checked 1000 bytes at 0x00020003
  - saw:

    ```text
    read 1000 bytes at 0x00020003, sha256 f8ce7c82c2573c305e2c18e2123f4a3a14509fd60791770a015bbf26a2ace343
    ```

- **1 - 2 s**: did: then read 1 byte at 0x0002007f
  - saw:

    ```text
    read 1 bytes at 0x0002007f, sha256 d10b36aa74a59bcf4a88185837f658afaf3646eff2bb16c3928d0e9335e945d2
    ```

- **1 - 2 s**: did: checked 600 bytes at 0x00021ff0 (across a block boundary)
  - saw:

    ```text
    read 600 bytes at 0x00021ff0, sha256 62d7498b069d77273382fcf2d515161536b7f6734796c9a5360574432d1f2627
    ```

- **2 - 3 s**: did: next, compared a copy of trace-b.bin with one byte changed (byte 7777) with the cartridge at 0x00020000
  - saw:

    ```text
    differs at 0x00021e61
    ```

- **3 - 4 s**: did: then read 1 byte at 0
  - saw:

    ```text
    read 1 bytes at 0x00000000, sha256 084fed08b978af4d7d196a7446a86b58009e636b611db16211b65a9aadff29c5
    ```

