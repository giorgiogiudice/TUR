# Session 05: Scratchpad and a restart

Capture: `session-05.pcapng` (readable form: `session-05.txt`), 48 USB events.
Times are approximate: seconds since the capture started, rounded, and not everything that happened in the room was noted.
Each "did" entry is one run of the gadget's Windows program; "saw" is what it printed.
Entries with a single time are things that happened while the program was running.

- **0 - 1 s**: did: put the file temp-h.bin (1000 bytes) into the scratchpad at 0
  - saw:

    ```text
    scratchpad: wrote 1000 bytes at 0x00000000
    ```

- **1 - 2 s**: did: put the file temp-i.bin (77 bytes) into the scratchpad at 0x000002a7
  - saw:

    ```text
    scratchpad: wrote 77 bytes at 0x000002a7
    ```

- **1 - 2 s**: did: next, checked 1200 bytes of the scratchpad at 0
  - saw:

    ```text
    scratchpad: read 1200 bytes at 0x00000000, sha256 13e46c5c7837df28ea188f686c1d78b329d9d43f0fa75eb7fa3b4ae11f4c5901
    ```

- **2 - 4 s**: did: next, restarted the cartridge
  - saw:

    ```text
    restarted
    ```

- **4 - 5 s**: did: read 1200 bytes of the scratchpad at 0 (after the restart)
  - saw:

    ```text
    scratchpad: read 1200 bytes at 0x00000000, sha256 655a3ef0465a9f30fddf25f4dde0c19a05c6f9069b83961800c1944165955273
    ```

- **5 - 6 s**: did: next, checked the cartridge information
  - saw:

    ```text
    firmware 2.3.7
    serial CW2-5E19A4
    storage 2097152
    scratchpad 40960
    ```

