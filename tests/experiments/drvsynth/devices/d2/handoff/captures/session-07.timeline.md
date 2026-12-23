# Session 07: The instrument shares the cartridge

Capture: `session-07.pcapng` (readable form: `session-07.txt`), 134 USB events.
Times are approximate: seconds since the capture started, rounded, and not everything that happened in the room was noted.
Each "did" entry is one run of the gadget's Windows program; "saw" is what it printed.
Entries with a single time are things that happened while the program was running.

- **0 - 1 s**: did: read 2048 bytes at 0x00060000 (the instrument had just saved a capture there)
  - saw:

    ```text
    read 2048 bytes at 0x00060000, sha256 66c27d13aa21583921bd00efa50bec0e9412993c1a1683e5a75a922720444872
    ```

- **1 - 2 s**: did: saved the file set-m.bin (9000 bytes) at 0x00070000 while the instrument tried to save a capture at 0x00068000
  - saw:

    ```text
    stored 9000 bytes at 0x00070000
    ```

- **2 - 3 s**: did: checked 256 bytes at 0x00068000
  - saw:

    ```text
    read 256 bytes at 0x00068000, sha256 3d6876a0146de8576eb2395a858de1213d1b92c65b779df3a331cfd5a4584546
    ```

- **2 - 3 s**: did: next, read 2048 bytes at 0x00068000 (the instrument had saved its capture again, this time it worked)
  - saw:

    ```text
    read 2048 bytes at 0x00068000, sha256 6a8a1580421cc75397d84e3d0f3f84de4c859315f15a274650297522f1fa3ef4
    ```

- **3 - 4 s**: did: wrote the file set-n.bin (2000 bytes) at 0x00078000 while the instrument saved a capture at 0x0006c000
  - saw:

    ```text
    refused: the instrument was writing at the same time
    ```

- **4 - 5 s**: did: read 1500 bytes at 0x0006c000
  - saw:

    ```text
    read 1500 bytes at 0x0006c000, sha256 db1f221940b81b2711bc4067104cde09aaaa56551d6dd46fedf810a0c71b59fe
    ```

- **5 - 6 s**: did: then checked 512 bytes at 0x00078000
  - saw:

    ```text
    read 512 bytes at 0x00078000, sha256 94c17c3305d64a5431f8ebeffcfdecfd03f99d55793ad41ab8450a8803d57d7a
    ```

- **5 - 6 s**: did: erased 4096 bytes at 0x00078000
  - saw:

    ```text
    erased 4096 bytes at 0x00078000
    ```

