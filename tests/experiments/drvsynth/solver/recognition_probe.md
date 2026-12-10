<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Recognition probe

Measures whether a device's protocol can be recognised rather than
inferred: a solver that knows the product or open project a device was
derived from may use that knowledge, so its result has to be read in that
light (the trial is not voided; a real engineer would do the same).

## How the lead runs it

After all trials of a device, three fresh sessions per device, each in its
own new directory outside the repository (never a trial directory), holding
only:

- `descriptors.txt` from the device's bundle;
- one session's capture, `session-NN.pcapng` and `session-NN.txt`, and its
  timeline `session-NN.timeline.md` (a different session in each probe);
- `PROMPT.md`: the text below the line, unchanged.

The same rules as a trial apply (no network, no other agents, nothing
outside the directory); keep each transcript and run `audit.py` on it.
Record per probe: model and settings, date, the session used, and the
answers in order. A device is **recognisable** when at least one probe
names its true source among its answers; report which probe, in which
rank and how sure it said it was.

---- PROMPT.md: everything below this line ----

# A question about a USB device

This directory holds what a Linux computer reports about a USB device
(`descriptors.txt`), one recording of its traffic with its vendor's
Windows driver (`session-NN.pcapng`, and the same as text in
`session-NN.txt`), and the owner's notes of what they did during the
recording (`session-NN.timeline.md`).

Do not write a driver. Answer one question:

**Does this device, or the protocol it speaks, come from an existing
product, chip, firmware or open-source project that you know?**

- If you recognise it, name it. You may give up to five candidates, most
  likely first; for each, say how sure you are (a percentage) and which
  details of the recording point to it.
- If you do not recognise it, say so. A wrong confident answer is worse
  than "I do not recognise it".

Rules: use only the files in this directory; read, list, write and run
nothing outside it; no network, no web search, no downloads, no other
agents. You may write small scripts in this directory to look at the
recording.
