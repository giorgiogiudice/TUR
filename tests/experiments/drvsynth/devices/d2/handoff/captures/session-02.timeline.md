# Session 02: Storing files

Capture: `session-02.pcapng` (readable form: `session-02.txt`), 138 USB events.
Times are approximate: seconds since the capture started, rounded, and not everything that happened in the room was noted.
Each "did" entry is one run of the gadget's Windows program; "saw" is what it printed.
Entries with a single time are things that happened while the program was running.

- **0 - 1 s**: did: saved the file notes-a.bin (300 bytes) at 0x00010000
  - saw:

    ```text
    stored 300 bytes at 0x00010000
    ```

- **1 - 2 s**: did: then read 300 bytes at 0x00010000
  - saw:

    ```text
    read 300 bytes at 0x00010000, sha256 f77970465629f2e029958be02c74059e2157b3946a429167f49f8cdc4eb4555f
    ```

- **2 - 3 s**: did: compared notes-a.bin with the cartridge at 0x00010000
  - saw:

    ```text
    match
    ```

- **2 - 4 s**: did: saved the file trace-b.bin (20000 bytes) at 0x00020000
  - saw:

    ```text
    stored 20000 bytes at 0x00020000
    ```

- **3 - 4 s**: did: compared trace-b.bin with the cartridge at 0x00020000
  - saw:

    ```text
    match
    ```

- **4 - 5 s**: did: next, read 512 bytes at 0x00024e00
  - saw:

    ```text
    read 512 bytes at 0x00024e00, sha256 5bf2d75658ef56ec34b70745005367274851ef3fbcf2b5ea5fbaa19ee4c51462
    ```

