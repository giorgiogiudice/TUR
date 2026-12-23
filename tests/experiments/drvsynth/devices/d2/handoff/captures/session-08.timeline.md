# Session 08: Restarts

Capture: `session-08.pcapng` (readable form: `session-08.txt`), 46 USB events.
Times are approximate: seconds since the capture started, rounded, and not everything that happened in the room was noted.
Each "did" entry is one run of the gadget's Windows program; "saw" is what it printed.
Entries with a single time are things that happened while the program was running.

- **0 - 3 s**: did: pressed the dock's restart button just as the program began reading 300 bytes at 0x00010000
  - saw:

    ```text
    refused: the cartridge is restarting
    ```

- **3 - 4 s**: did: read 300 bytes at 0x00010000
  - saw:

    ```text
    read 300 bytes at 0x00010000, sha256 f77970465629f2e029958be02c74059e2157b3946a429167f49f8cdc4eb4555f
    ```

- **3 - 5 s**: did: next, restarted the cartridge
  - saw:

    ```text
    restarted
    ```

- **5 - 6 s**: did: then looked up the cartridge information
  - saw:

    ```text
    firmware 2.3.7
    serial CW2-5E19A4
    storage 2097152
    scratchpad 40960
    ```

- **6 - 7 s**: did: checked 64 bytes of the scratchpad at 0
  - saw:

    ```text
    scratchpad: read 64 bytes at 0x00000000, sha256 f5a5fd42d16a20302798ef6ed309979b43003d2320d9f0e8ea9831a92759fb4b
    ```

