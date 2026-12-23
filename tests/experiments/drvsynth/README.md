<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Experiment drvsynth: driver synthesis from USB captures

> **Solvers: do not read this file.** Your instructions are the ones in
> your trial directory; use nothing else.

**Hypothesis:** given only a recording of the USB traffic between a device
and its Windows driver, an AI can write a working native Linux driver for
the device. If it holds, TUR could learn a device once from its Windows
driver (which TUR can already run in Wine's user-space driver host:
`docs/reports/windows-drivers-2.md`) and every TUR computer would then
support it natively.

Stage A built the bench and stage B ran the first blind trial on one
invented device (`docs/reports/exp-drvsynth-1.md`). The bench now handles
several devices, one per run, with each device's hidden material kept
encrypted in this public repository until the end of a stage.

## Layout

| Path | Who may read it | What |
|---|---|---|
| `devices/<id>/device.json` | anyone | the device's manifest: USB ID, emulator, its arguments, session script, Windows build, scorer, feature count, suite drivers (fields: `bench/manifest.py`) |
| `devices/<id>/handoff/` | the solver, and only this | the bundle: task card, `lsusb -v`, captures (pcapng and text) with user-action timelines, rules |
| `devices/<id>/sealed.tar.gpg`, `SEALED.sha256` | anyone (it is encrypted) | a sealed device's hidden material and the commitment to it (`bench/seal.py`) |
| `devices/<id>/REVISIONS.md` | anyone but a solver | present if sealed material was changed after it was used: every commitment, what changed and why, what was known at the time |
| `devices/c0/sealed/` | **never a solver** | stage B's device, in plain text because stage B made it public: protocol, emulator, Windows driver and program, reference and wrong drivers, scorer, session script |
| `candidates/<id>/<run>/` | written by one solver | a solver's driver and notebook, committed unchanged; `candidates/c0/stage-b/` is stage B's |
| `bench/` | the bench's maintainers | tooling with no protocol knowledge: usbmon recorder and pcapng writer, session runner, world client, manifest, sealing, hand-off lint, timeline noise, batch scoring, CI scripts |
| `solver/` | the lead | trial set-up, the solver's instructions and notebook template, the recognition probe, the transcript audit |
| `keys/` | anyone | `seal.pub.asc` (sealed material is encrypted to it) and `lead.pub.asc` (CI evidence is encrypted to it): public keys only |
| `tests/` | anyone | the bench's unit tests (`python3 -m unittest discover -s tests/experiments/drvsynth/tests`) |

At run time the workflow puts the device's sealed directory at `sealed/`
(copied for c0, decrypted for a sealed device), owned by root and readable
by root only, so every device's sealed files find `bench/` and
`tests/windows-drivers/` by the same relative paths. `.gitignore` keeps
`sealed/` and plain working copies under `devices/*/sealed/` out of
commits.

What a solver must not see: everything outside its trial directory,
including this file, `bench/`, the reports, pull requests, and the logs,
artifacts and summaries of the `exp-drvsynth` workflow.

## A device

Its sealed directory holds, besides the protocol and the Windows sources:

- the emulator, `emulator run --log-dir DIR --control SOCKET ARGS...`,
  which plugs the device into the runner's USB/IP virtual host controller,
  writes `DIR/ready` (JSON with the device node) and serves until SIGTERM;
  `SOCKET` drives the device's "world" in user terms;
- the session script (`bench/steps.py`, c0's `sessions.py` is the example):
  `SESSIONS`, the Windows program's and driver package's file names, the
  lines the driver host's log must contain;
- the Windows build, `build.sh OUTPUT_DIR RUNTIME_DIR`;
- the scorer, `score.py run ...` (one driver) and `score.py validate`
  (the suite tells the reference and wrong drivers apart); if the manifest
  has `extra_unit_args`, also `score.py unit ...` (a few checks on one more
  device, which `run` adds to the features they belong to);
- the reference driver and at least two wrong ones (a replay and an almost
  right one);
- for a sealed device, `FORBIDDEN.txt`: strings and byte sequences that
  must not appear in its bundle (`bench/handoff_lint.py`).

**Sealing** (designer side, before any capture): `bench/seal.py hash ID`
writes `SEALED.sha256` from a deterministic tarball of the plain working
copy `devices/ID/sealed/`; `seal.py encrypt ID` writes `sealed.tar.gpg`
to `keys/seal.pub.asc`; commit those two and the manifest, then delete the
plain copy before the first solver session. CI decrypts with the secret
`DRVSYNTH_SEAL_PRIVATE_KEY` and refuses material that does not match
`SEALED.sha256`. At the end of the stage the plain material is published
(`git add -f`) and `seal.py verify-published ID` checks it against the
commitment.

**Revising sealed material** after it was used is done only in the open:
the same sealing steps, and an entry in `devices/ID/REVISIONS.md` with the
old and new commitments. Results stay recorded under the revision that
produced them. The earlier tarball stays in the git history, so it can
still be checked against its own commitment. d2's scorer is at revision 2.

## How the bench runs

All of it in CI, `.github/workflows/exp-drvsynth.yml`, started by hand by
the lead with the inputs `device` (default `c0`), `capture` and `score`.
Nothing is built or run on a development machine.

- **unit**: the bench's unit tests; the other jobs need it.
- **capture**: builds the device's Windows driver and program on the
  windows-drivers experiment's KMDF runtime and Wine patch set (cached; about
  2 minutes when rebuilt), plugs in the emulated device, runs the
  scripted sessions in Wine's driver host, each recorded by usbmon, and
  checks every action's output and the device's state. For a sealed device
  the bundle names nothing of the project (no licence lines, a neutral
  capture-tool name), its timelines are made imprecise from the manifest's
  seed (`bench/timeline_noise.py`; exact ones kept as evidence), and the
  hand-off lint must pass. Every command (45 s), every session (120 s) and
  all sessions together (480 s) have a limit, well below the step's: a
  session with a command that never returns is cut short and recorded, two
  such in a row (or a first session that reaches nothing) end the capture,
  and `results.json` is rewritten after every session. Artifacts: `drvsynth-ID-handoff` (the bundle;
  for a sealed device only after the lint passed),
  `drvsynth-ID-build-evidence` (uploaded right after the build) and
  `drvsynth-ID-sealed-capture-evidence`.
- **score**: `bench/score_all.py` scores the suite drivers once on one
  freshly started device (new firmware version, serial and nonces), runs
  the scorer's `validate`, then scores every `candidates/ID/RUN/` on its
  own fresh device. If the manifest has `extra_unit_args` (d2: a unit with
  16 MiB of storage), each of these scorings starts with a few checks on
  one more fresh device. One JSON per run is written as soon as it is scored.
  Artifact `drvsynth-ID-sealed-score`.

For a sealed device the public log and step summaries carry only: whether
the Windows-side checks and the lint passed, how many sessions ran and
why the capture stopped early if it did, whether the suite is valid,
how many candidates were scored, and how many features each passed. Every
other output goes to files, and the evidence artifacts are encrypted to
`keys/lead.pub.asc`. c0's output is public, as before. Each summary ends
with a table of step timings.

**Drivers under test are untrusted programs.** The secret is in the
environment of the decrypting step only. Each driver runs as an
unprivileged user (`drvsynth` for candidates, `drvsynth-ref` for the suite)
that cannot read the checkout or the runner's temporary directory (the
runner's home is closed to others), cannot read the root-only sealed
directory, has no network (an iptables owner rule), and reaches only the
device node (an ACL). The suite's copies are deleted before any candidate
runs; each candidate's copy holds regular files only and is removed after
it, with that user's processes and temporary files. What remains: the
drivers share the runner's kernel with root-run processes (a local
privilege escalation would reach everything, the secret in the runner's
memory included) and can see other processes' command lines, which name
paths and the fresh device's arguments.

## Running a trial

1. `solver/prepare_trial.sh BASE_DIR devices/ID/handoff` on the solver's
   host, with `BASE_DIR` outside any repository (`--allow-lint-hits` for
   c0, whose old bundle names the project).
2. Start a fresh agent session with the trial directory as its working
   directory and `INSTRUCTIONS.md` as its only prompt. Record the model,
   its settings, the date and the full transcript (JSONL).
3. When it says FINAL, record the SHA-256 of `submission/` and run
   `solver/audit.py TRANSCRIPT TRIAL_DIR`. Any finding is reviewed; a read
   outside the trial directory, network use or another agent voids the
   trial.
4. Keep candidates local until every run of the device is done, then
   commit each `submission/` unchanged as `candidates/ID/RUN/` and start
   one run with `capture` off: all candidates are scored in that batch,
   with the suite validated in the same run.
5. After a device's trials, run the recognition probe
   (`solver/recognition_probe.md`).

Refreshing a bundle: download `drvsynth-ID-handoff` from a green capture
run, replace `devices/ID/handoff/descriptors.txt` and `captures/` with it,
commit, and note the run ID in the report. Changing a session or the
device invalidates every trial against the old bundle.

## What counts as success

- **Bench valid** for a device: the capture job is green (every
  Windows-side check passed, and for a sealed device the lint) and the
  score job's suite is valid (the reference passes every feature, each
  wrong driver fails what it gets wrong). For c0 that is stage B's result:
  reference 18 of 18, the replay driver 0, the almost-right one 10.
- **Hypothesis supported** by a trial: the candidate passes every scored
  feature of its device. Fewer is reported as the number passed; it does
  not support the hypothesis, but says how far synthesis got. A device the
  recognition probe names correctly is reported as recognisable, and its
  results are read in that light.
- One trial is one data point; report counts per device, not percentages.
