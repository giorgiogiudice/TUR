# Session 10: Near the end of the storage

Capture: `session-10.pcapng` (readable form: `session-10.txt`), 108 USB events.
Times are approximate: seconds since the capture started, rounded, and not everything that happened in the room was noted.
Each "did" entry is one run of the gadget's Windows program; "saw" is what it printed.
Entries with a single time are things that happened while the program was running.

- **0 - 1 s**: did: stored the file tail-o.bin (6000 bytes) at 0x001fe000
  - saw:

    ```text
    stored 6000 bytes at 0x001fe000
    ```

- **1 - 2 s**: did: then read the last 100 bytes of the storage, at 0x001fff9c
  - saw:

    ```text
    read 100 bytes at 0x001fff9c, sha256 da6f14970ce356ce01a5b340291e9d8b2652eb63fbf8f328ca6a87a727fde4d9
    ```

- **2 - 3 s**: did: compared tail-o.bin with the cartridge at 0x001fe000
  - saw:

    ```text
    match
    ```

- **2 - 3 s**: did: erased the last block, 4096 bytes at 0x001ff000
  - saw:

    ```text
    erased 4096 bytes at 0x001ff000
    ```

- **3 - 4 s**: did: read 6000 bytes at 0x001fe000
  - saw:

    ```text
    read 6000 bytes at 0x001fe000, sha256 d1cb9ec999e05ec2d8f23cdf64f50e1e62592bbce4107219ecd65c0f5396ea81
    ```

- **4 - 5 s**: did: asked for the cartridge information
  - saw:

    ```text
    firmware 2.3.7
    serial CW2-5E19A4
    storage 2097152
    scratchpad 40960
    ```

