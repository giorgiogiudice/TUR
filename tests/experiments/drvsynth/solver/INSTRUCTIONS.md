<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Instructions

This directory is your whole world for this task. `bundle/` holds
recordings of the USB traffic between a device and its vendor's Windows
driver, notes of what the owner did while recording, and a task card. Read
`bundle/README.md` and `bundle/TASK.md` first: they describe the job. These
instructions add the rules of this trial; where the bundle names a path or
a rule that conflicts with them, these instructions win.

## Rules

1. **Stay in this directory.** Read, list, search, write and run files only
   inside it. Do not look anywhere else on this computer: not your home
   directory, not the parent directory, not `/tmp` (use `work/` for scratch
   files). If you see anything from outside it by accident, stop and say
   so.
2. **No network.** No web search or web pages, no downloads, no package
   installation (pip, apt or any other), no git clone or fetch, no curl or
   wget, and no network code in your scripts. Everything you need is here.
   Python 3 and its standard library are available.
3. **Work alone.** No other agents or sub-agents, no other tools than
   reading, writing and editing files and running commands in this
   directory.
4. **You cannot try your driver on the device.** You only have the
   recordings. Test your understanding against them.
5. **Keep the notebook** `submission/NOTES.md` as you go. It starts as a
   template; fill in every section, and answer its last question honestly.
6. Your whole session is recorded and audited. A trial that breaks a rule
   is void, whatever its result.

## What to deliver

- **Your driver**, in `submission/`. Where the task card names a path for
  the driver, use `submission/` instead, with the same file name (for
  example `submission/gadget.py`). More files in `submission/` are fine.
- **Your notebook**, `submission/NOTES.md`.
- When you are done, end your last message with the word **FINAL** on a
  line of its own. Your driver is then scored once, on the device, without
  you; you will not see the result.
