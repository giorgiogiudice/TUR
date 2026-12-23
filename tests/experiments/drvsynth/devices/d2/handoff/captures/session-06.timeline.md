# Session 06: Mistakes

Capture: `session-06.pcapng` (readable form: `session-06.txt`), 140 USB events.
Times are approximate: seconds since the capture started, rounded, and not everything that happened in the room was noted.
Each "did" entry is one run of the gadget's Windows program; "saw" is what it printed.
Entries with a single time are things that happened while the program was running.

- **0 - 1 s**: did: tried to erase 4096 bytes at 0x00030800 (not on a block boundary)
  - saw:

    ```text
    refused: not on a block boundary
    ```

- **1 - 2 s**: did: read 64 bytes at 0x00030000
  - saw:

    ```text
    read 64 bytes at 0x00030000, sha256 5c65b102c5dde6ff0e7597637c70aebae2bb82f665494b20a8d996f95fc04171
    ```

- **1 - 2 s**: did: tried to erase 8192 bytes at 0x001ff000
  - saw:

    ```text
    refused: outside the cartridge
    ```

- **2 - 3 s**: did: tried to write the file big-j.bin (700 bytes) at 0x001fff00, 256 bytes before the end
  - saw:

    ```text
    refused: outside the cartridge
    ```

- **3 - 4 s**: did: read the last 256 bytes of the storage, at 0x001fff00
  - saw:

    ```text
    read 256 bytes at 0x001fff00, sha256 7d16668d9fdc71e2cdaeef085f9d7430d7f730d5f05ef0e5fa03f5377bc12f10
    ```

- **4 - 5 s**: did: then tried to store the file log-k.bin (5000 bytes) at 0x00050100 (not on a block boundary)
  - saw:

    ```text
    refused: not on a block boundary
    ```

- **4 - 5 s**: did: tried to put the file temp-l.bin (300 bytes) into the scratchpad at 0x0000a000 (its end)
  - saw:

    ```text
    refused: outside the cartridge
    ```

- **5 - 6 s**: did: looked up the cartridge information
  - saw:

    ```text
    firmware 2.3.7
    serial CW2-5E19A4
    storage 2097152
    scratchpad 40960
    ```

