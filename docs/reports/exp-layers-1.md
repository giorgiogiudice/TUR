<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# exp-layers-1 — Layered Windows prefixes: a shared base, thin application layers, a registry rebase (experiment)

> **Status: measured on both kernels, on Fedora 45's also with SELinux
> enforcing; neither kill criterion fired.** The hypotheses and kill
> criteria were committed before any run (`tests/experiments/layers/README.md`,
> commit `10f6a64`). Run 43551944434 (commit `07ffc99`, 14 November 2026)
> measured the container job on the runner's kernel (Ubuntu's
> 7.0.0-1017-azure): 126 stages passed, none failed. On Fedora 45's kernel
> 7.3.8-300.fc45, in a virtual machine, scope "kernel" (preflight,
> file-system matrix, H1, two applications on layers on each of three file
> systems, H5): run 48337217039 (commit `96d3e49`, 9 December 2026) with
> SELinux disabled, and run 48362883308 (commit `0c0bfaa`, the same day)
> with SELinux enforcing under Fedora's targeted policy, the user in a
> desktop session's `unconfined_t`. Every stage of both passed, with no
> harness error; under enforcing no denial was logged except two deliberate
> ones that show the log worked. Kill criterion 1 did not fire on that
> kernel, with or without SELinux, and nothing in the sandbox was weakened.
> Kill criterion 2 did not fire in November. **Not measured:** the image and
> its kernel 7.3.3; H3, H4 and the ten-application comparison on Fedora
> 45's kernel; the sandbox without network; an SELinux policy that confines
> the application (TUR has none) (section 11).

```text
TUR DEVELOPMENT REPORT

Task ID:          exp-layers-1 (time-boxed research spike "layers")
Subsystem:        Windows compatibility (Universal Runtime Manager); no TUR
                  service is changed
Build ID:         not applicable: this task builds no image
Source revision:  exp/layers (pull request 133); runs at 07ffc99, 96d3e49
                  and 0c0bfaa

SUMMARY
- What changed: an experiment, not a feature. A prototype in Python under
  tests/experiments/layers composes a Windows application's Wine prefix at
  launch from a shared read-only base layer and a thin writable application
  layer, with overlayfs mounted by bubblewrap inside the sandbox's own user
  namespace; and rebases a layer's registry onto a new base (three-way).
  A workflow runs it under Fedora 43's and Fedora 45's Wine, and on Fedora
  45's kernel in a virtual machine.
- Why: a prefix per application costs tens of seconds and about 1.3 GB each,
  every Wine update must update every prefix, and applications that belong
  together cannot see each other.

FILES
- Added: tests/experiments/layers/** (README.md with the hypotheses,
  winereg.py, layerlib.py, lrun.py, experiment.py, fsmatrix.py, report.py,
  fs-setup.sh, container.sh, vm.sh, vm-init.sh, vm-inner.sh, rt/),
  .github/workflows/exp-layers.yml, docs/reports/exp-layers-1.md
- Modified: none
- Removed: none

BUILD
- Command: none on a development machine. CI builds two small test programs
  with mingw-w64 (tests/experiments/layers/rt/build.sh)
- Result: the two test programs built in run 43551944434 (stage new)
- Warnings: none known

TESTS
- Unit tests: winereg.py --self-test (24 checks of the registry format, the
  diff, the replay and the three-way rebase) is the first step of each CI
  stage. On the development machine only the Python modules' own logic was
  exercised, on scratch files, with Wine and bubblewrap replaced by
  stand-ins: that finds mistakes in the harness and measures nothing
- Integration tests: workflow exp-layers. Run 43551944434: job layers
  passed (126 stages passed, 0 failed); job kernel failed in the harness
  before it measured anything (fixed in 7ac9b42). Runs 48337217039 (SELinux
  disabled) and 48362883308 (SELinux enforcing), scope kernel: job kernel
  passed, phases preflight, h1, mini and safety, no harness error; the
  second's verdict line "SELinux: enforcing (verified)" (section 8.0)
- Boot tests: NOT RUN (nothing here can affect boot)
- Hardware tests: NOT RUN (hosted runners; a virtual machine for the kernel)
- Performance tests: run 43551944434 on the runner's kernel, runs
  48337217039 and 48362883308 on Fedora 45's kernel in a virtual machine
  (section 8)

DIAGNOSTICS
- Log paths: CI artifacts exp-layers-evidence and exp-layers-kernel-evidence
  (results.json, fsmatrix*.json, one log per sandbox run, screenshots)
- Diagnostic bundle path: not applicable
- Relevant error IDs: none (no TUR error code is produced by a prototype)

RECOVERY
- Rollback procedure: delete tests/experiments/layers, the workflow and this
  report; nothing else refers to them
- Recovery tested: not applicable

KNOWN LIMITATIONS
- See section 11. The first of them: not the image and not its kernel
  7.3.3; the rebase and groups ran only on the runner's kernel.

NEXT SAFE ACTION
- The owner's decisions in section 10. Before tur-runtime changes: H3, H4
  and the sandbox with --unshare-net on 7.3, best on the image's kernel
  (vm-inner.sh runs only four phases: a harness change); and a way to know
  that a layer's previous sandbox has released its overlays (section 8.0).
```

## The answer

**Yes on Fedora 45's kernel, as far as it was measured, with SELinux
enforcing as well as without.** In a virtual machine on Fedora 45's kernel
7.3.8-300.fc45, an unprivileged user inside TUR's sandbox, with
`--disable-userns` kept, had bubblewrap mount the two overlays. A layer was
made in 1.1 to 3.3 ms and held about 320 bytes, against 12 to 15 s and
1 653 MB for a plain prefix. Wine started in it as fast as in a plain
prefix. 7-Zip and Notepad++ installed, started, passed their checks and
uninstalled on layers on ext4, on ext4 with a case-folded drive C:, and on
btrfs. All seventeen safety attempts went the expected way. Run 48337217039
did this with SELinux disabled; run 48362883308 repeated it with Fedora's
targeted policy enforcing, the user in a desktop session's `unconfined_t`
and the layers labelled as a user's `~/.local/share`: the same results,
every phase within about a second of its time without SELinux, and no
denial logged except two made on purpose to show the log worked. On the
runner's kernel (Ubuntu's 7.0, run 43551944434) the idea had already worked
for all eight installers, and five applications moved from Fedora 43's Wine
to Fedora 45's by the registry rebase and passed again; the base hashed the
same throughout. The case-folded drive C: that failed on the runner's
kernel works on 7.3.8. It works only where every layer of drive C: is
folded, which the two-overlay arrangement provides (sections 8.1, 8.2).
Not measured: the image or its kernel 7.3.3; the rebase, groups and ten
applications on 7.3; the sandbox without network; an application confined
by an SELinux policy of its own, which TUR does not have (section 11).

Two things are known from reading, that the measurements cannot overturn
and that shaped the design:

1. **Letting Wine update a layered prefix would copy the whole base into the
   layer.** `wineboot --update` opens every Wine-owned DLL in `system32` for
   reading and writing, truncates it and writes it again, changed or not
   (`dlls/setupapi/fakedll.c`, `create_dest_file` and `install_fake_dll`,
   Wine 11.20). On overlayfs, opening a lower file for writing copies it up.
   So with layers a Wine update cannot be "run `wineboot --update` in every
   prefix", which is what `tur-runtime`'s `migrate` does today. The base is
   replaced, and each layer has to be moved onto it: that is the registry
   rebase (H3), and without it the idea has no update story at all.
2. **A case-folded drive C: cannot live inside one overlay with the rest of
   the prefix.** On the kernel TUR ships (7.3), overlayfs accepts case-folded
   layers only when every directory of every layer agrees: the mount is
   refused when the layer roots differ ("case-insensitive directory on … is
   inconsistent", `fs/overlayfs/params.c`), and a lookup that meets a
   directory of the other kind fails (`ESTALE` "parent wrong casefold",
   `EREMOTE` "child wrong casefold", `fs/overlayfs/namei.c`). A prefix has an
   ordinary root (the registry files, `dosdevices`) and, with `--casefold`,
   a folded `drive_c`. The prototype therefore mounts **two** overlays: one
   for the prefix's root, one for drive C: on top of it. Measured on 7.3.8:
   it works without privilege (sections 8.1, 8.2).

## 1. The idea, and what was built

| Layer | Holds | Written |
|---|---|---|
| Base | A freshly initialised Wine prefix for one Wine build | Once per Wine build |
| Runtime (optional) | A redistributable component several applications need | Once |
| Application | What its installer and the application wrote | By that application |
| Data | The person's documents: the private home that the profile's folders link into | By the person's applications |

Composed at launch, inside the sandbox:

```
/tur/prefix            overlay: lower = base/root [, runtime/root, …]   upper = layer/root
/tur/prefix/drive_c    overlay: lower = base/c    [, runtime/c, …]      upper = layer/c
/tur/home              bind:    layer/home (the data)
```

Three choices that are not obvious:

- **Two overlays**, as above, so that a case-folded drive C: stays possible
  and so that one layout serves both.
- **The same two paths in every sandbox** (`/tur/prefix`, `/tur/home`),
  whatever lies under them. Today `tur-runtime` mounts a prefix at its own
  host path, so the path names the application. A base must be the same
  bytes for every application: nothing in it may name one. (What a prefix
  holds of its own path: `dosdevices/c:` is `../drive_c` and `z:` is `/`,
  both independent of it; the profile's Documents, Desktop and so on are
  links into `$HOME` when those directories exist. With one `$HOME` path
  for all, those links are valid in every layer, and they are what puts
  the person's documents outside the application layer.)
- **The registry is kept as a record of changes**, beside the layer, not
  only as the three files Wine writes (section 4).

The prototype (`tests/experiments/layers/`) is about 3 500 lines of Python.
It does not use `tur-runtime`: the service creates a fresh prefix for every
installation and refuses an existing one (`TUR-WINDOWS-PREFIX-002`), so it
cannot be asked to install into a composed prefix. The sandbox is written out
again from `services/tur-runtime/src/sandbox.rs`; installing and removing use
the commands `runtime-manager.md` documents; the application checks are the
functions of `tests/windows-runtime/apps.py`, imported unchanged.

## 2. What Wine does (read in Wine 11.20's source)

From `server/registry.c`, `server/unicode.c`, `programs/wineboot/wineboot.c`
and `dlls/setupapi/fakedll.c` at tag `wine-11.20` (the GitHub mirror).

**The registry is three text files, each rewritten whole.**

- `system.reg` is `HKEY_LOCAL_MACHINE`, `user.reg` is `HKEY_CURRENT_USER`,
  `userdef.reg` is `HKEY_USERS\.Default` (`init_registry`).
- A branch is saved only when something in it changed (`save_branch` returns
  at once unless the branch has `KEY_DIRTY`), every 30 seconds
  (`save_period`) and when the server exits (`flush_registry`).
- It is saved into a temporary file `reg<pid><n>.tmp` in the prefix, which
  is then renamed over the old file. (When the old file has more than one
  link or is not a regular file, it is truncated and written in place.) On
  overlayfs this is a new file in the upper layer that replaces a lower one:
  no copy-up of the old file, but from then on **the layer holds a complete
  registry and the base's is hidden**. That is the freeze the task
  describes.
- Format: `WINE REGISTRY Version 2`, a comment naming the branch,
  `#arch=win64`, then per key `[Path\\Escaped] <seconds since 1970>`,
  `#time=<hex, 100 ns since 1601>`, optionally `#class="…"` and `#link`,
  then one line per value: `"name"=` or `@=`, followed by `"string"`,
  `str(2):"…"`, `str(7):"…"`, `dword:%08x`, `hex:…` or `hex(type):…`, hex
  wrapped with a trailing backslash (`save_subkeys`, `dump_value`).
- A key is written only when it has values, or no subkeys, or a class, or is
  a symbolic link; a key that only has subkeys exists through them. Volatile
  keys are never written (`save_subkeys`).
- Loading (`load_keys`): the seconds on the bracket line set the key's time
  unless `#time=` already did (`update_key_time` only sets a time on a key
  that has none); unknown `#` options are ignored; a malformed line is
  reported on standard error ("Malformed value", "Unrecognized input") and
  skipped, it does not stop the load. The prototype looks for those messages
  after every rebase.
- Names are compared without regard to case, 16-bit unit by unit, the
  shorter first when one is a prefix of the other (`find_subkey`,
  `find_value`, `memicmp_strW`). Subkeys and values are kept sorted that
  way, so that is the order of the file. Strings are written in ASCII with
  escapes (`dump_strW`): a backslash before a backslash and before the two
  delimiters, `\x%04x` or `\x%x` above 127, C or octal escapes below 32.

**Starting Wine writes to the prefix even when the program does nothing.**

- `wineboot --init`, which Wine runs at the start of a session (the caller
  is in ntdll and was not read here), opens `<prefix>/.update-timestamp`
  **for reading and writing** before it reads it (`update_timestamp`:
  `_wopen(file, O_RDWR)`). On overlayfs that copies the (tiny) file into
  the layer. It holds `disable` in every prefix `tur-runtime` makes, so
  nothing more happens.
- `wineboot` then writes hardware, computer-name and environment keys
  (`create_hardware_registry_keys`, `create_dynamic_registry_keys`,
  `create_computer_name_keys`, …). Whatever of that is not volatile makes
  `HKEY_LOCAL_MACHINE` dirty, so `system.reg` is written again. This is the
  "noise" the rebase has to tell from an application's changes; how much
  it is was not read but is measured, in an empty layer (section 8.3).

**An update rewrites every DLL.** See "The answer", point 1. The same
function keeps a file that is not Wine's own ("is not a fake dll, not
overwriting it"): a native DLL an installer put into `system32` survives a
Wine update. The rebase's rule for files is the same (section 4.4).

## 3. What the kernel and bubblewrap do (read)

**overlayfs without privilege** (`fs/overlayfs/` and
`Documentation/filesystems/overlayfs.rst` at tag `v7.3`):

- A mount inside a user namespace must use `userxattr`: overlayfs then keeps
  its marks in `user.overlay.*` instead of `trusted.overlay.*`.
- `userxattr` switches `redirect_dir` and `metacopy` off (`params.c`:
  "Resolve userxattr -> !redirect && !metacopy dependency"). Without
  `redirect_dir`, renaming a directory that exists in a lower layer fails
  with `EXDEV` (documented under "renaming directories": "return EXDEV
  error: this error is returned by rename(2) when trying to move a file or
  directory across filesystem boundaries … This is the default behavior").
  Directories an application created itself are in its own layer and rename
  normally. Without `metacopy`, a `chmod` or a mere open-for-writing of a
  lower file copies its whole content.
- Case folding: section "The answer", point 2; in addition the layers must
  have the same encoding and strict encoding is refused (`super.c`).
- Whiteouts (a deleted lower file) are character devices 0:0 in the upper
  layer. Groups and trial layers rely on overlayfs honouring them, and
  `user.overlay.opaque`, in a layer that is later used as a lower layer;
  the groups test exercises that.

**bubblewrap** (`bubblewrap.c` at `v0.11.0`; Fedora 45 had 0.13.1 in every
run):

- `--overlay-src SRC` (repeatable, bottom layer first) followed by
  `--overlay RWSRC WORKDIR DEST` mounts
  `upperdir=RWSRC,workdir=WORKDIR,lowerdir=<top>:…:<bottom>,userxattr` on
  DEST, after it has entered the new user and mount namespaces. The layer
  directories are named through the old root (`/oldroot`), which is gone
  when the program starts, so they should have no path inside the sandbox;
  the safety test looks.
- The options are refused in setuid mode ("not permitted in setuid mode").
  Fedora's bubblewrap is not setuid.
- Nothing else about the sandbox changes: the same namespaces, the same
  `--disable-userns`. That the program is left without a capability to
  mount with is checked by the safety test.

## 4. The registry rebase

`tests/experiments/layers/winereg.py`. Values are kept as the text Wine
wrote and compared as text (every file was written by the same
`dump_value`); key and value names are decoded with Wine's escape rules and
compared without case.

### 4.1 The record of changes

After an application ran, the layer's registry files are compared with the
registry of everything below the layer, and the difference is stored beside
the layer (`regdelta/<file>.json`), with what was there before:

| Operation | Recorded |
|---|---|
| A key was created | Its path, time, class, link flag, values |
| Values were set | The new text and the old text (or "there was none") |
| Values were deleted | The name and the old text |
| A key was deleted with everything under it | The path, and a digest of every key that was under it |

Times alone are not a change. A key that Wine no longer writes because it
now only has subkeys is not "deleted": existence is "written, or an ancestor
of something written".

### 4.2 The replay

`rebased = replay(new base's registry, record)`:

| The record says | The new base has | Result |
|---|---|---|
| set value V to x (was y) | y | x |
| set value V to x (was y) | x | nothing to do |
| set value V to x (was y) | z, another value | **conflict** `change-vs-change` |
| set value V to x (was y) | no V | **conflict** `change-vs-delete` |
| set value V to x (was absent) | another value | **conflict** `add-vs-add` |
| delete value V (was y) | y | deleted |
| delete value V (was y) | z | **conflict** `delete-vs-change` |
| delete key K | K as it was | deleted with its subtree |
| delete key K | K, with something under it changed | **conflict** `delete-vs-change` |
| change inside key K | K no longer exists | **conflict** `change-vs-delete`; K is made again |

A conflict is settled for the application by default (its value is what it
will look for) and always listed; `prefer="base"` is the other policy. The
result is written through a temporary file and a rename, in Wine's order,
leaving out the keys Wine itself would leave out.

### 4.3 Noise

What Wine rewrites in a registry by merely starting is measured once per
base: an empty layer, `wine cmd /c exit` twice, the record of that layer.
Every (key, value) pair in it is left to the new base during a rebase
instead of being replayed: Wine will write it again anyway, and replaying an
old Wine's value over a new Wine's is exactly the wrong thing.

### 4.4 Files

A file in the layer that also exists in the old base is compared with it. If
it is byte for byte the old base's file it is only there because something
opened or touched it (the `.update-timestamp` above, for one): it would hide
the new base's file, so it is dropped. If it differs, the application put it
there on purpose (a native DLL): it is kept, as Wine's own update keeps it,
and reported; if the new base's file changed too, that is reported as
"both changed". A file of the layer's own that the new base now also has is
reported as hiding it. Whiteouts and opaque directories are counted.

### 4.5 One mechanism for three things

"What lies below the layer" is the base today. With a group it is the base
plus the other application's recorded changes. The same replay then serves
a Wine update (the base changed), joining a group (the registry below gains
another application's keys) and leaving it (it loses them). That is why the
record is kept, rather than recomputed from files at the moment of a
rebase: the old base may be gone by then.

## 5. The sandbox, side by side

The prototype's command lines, as every run wrote them to the evidence
(`sandbox-plain.txt`, `sandbox-layered.txt`). Everything but the last block
is `tur-runtime`'s, option for option, in the form for an application that
may use the network: `tur-runtime` adds `--unshare-net` when it may not, and
no run used that form. In each run the two lines differ only in the
prefix's mounts:

```
bwrap --unshare-user --unshare-ipc --unshare-pid --unshare-uts --unshare-cgroup-try
      --disable-userns --die-with-parent --new-session
      --ro-bind /usr /usr --ro-bind /etc /etc
      --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 …
      --proc /proc --dev /dev [--dev-bind /dev/ntsync /dev/ntsync]
      --ro-bind-try /sys/block /sys/block … --tmpfs /tmp
      --ro-bind /tmp/.X11-unix/X<n> /tmp/.X11-unix/X<n>

  today:    --bind PREFIX /tur/prefix
            --bind HOME   /tur/home

  layered:  --overlay-src BASE/root  [--overlay-src LOWER/root …]
            --overlay     LAYER/root LAYER/work-root  /tur/prefix
            --overlay-src BASE/c     [--overlay-src LOWER/c …]
            --overlay     LAYER/c    LAYER/work-c     /tur/prefix/drive_c
            --bind        LAYER/home /tur/home

      [--ro-bind FILE FILE] [--bind GRANT GRANT …]
      --remount-ro / --chdir DIR -- <supervisor> wine PROGRAM …
```

What the boundary rests on, confirmed on both kernels (section 8.6): the
base and other applications' layers have no path in the sandbox; the
program has no capability with which to mount, remount or unmount; a write
to a base file through the view lands in the application's own layer.

## 6. Method

| Hypothesis | Phase of `experiment.py` | What is recorded |
|---|---|---|
| H1 speed and space | `h1`, on ext4, ext4 with a folded drive C:, btrfs; in the containers and in the virtual machine | Time and bytes of a plain prefix (twice) and of a layer (five times); Wine's first start in a layer and what the layer holds after; `wine cmd /c exit` six times each, alternating; a copy of a plain prefix |
| H1, case folding | `fsmatrix.py`, as root only to read the kernel log | Thirteen arrangements of layers × about thirty operations, mounted in a user namespace and again through bubblewrap |
| H2 correctness | `layered`, `plain`, `remove-layered` | The eight installers: install, first window, functional check, uninstall, on layers and on plain prefixes; the base's SHA-256 before and after |
| H3 rebase | `old-base` (Fedora 43's Wine), `update`, `rebase` (Fedora 45's) | Byte-for-byte round trip of every base registry file; the five applications before and after; conflicts; Wine's complaints; the noise |
| H4 groups | `groups` | 7-Zip seen from Notepad++: absent, present, absent; registry both ways; a runtime layer |
| H5 safety | `safety`, in the containers and on the 7.3 kernel | Seventeen attempts from inside; hashes of the base and of another layer |
| Also | `update`, `disk`, `extras` | `wineboot --update` three ways; ten applications; identical files; snapshot, rollback, reset, trial layers |

Environment. **Not the TUR image.** Job `layers`: a hosted Ubuntu 24.04
runner; Fedora 43's and Fedora 45's containers with their own Wine; the
runner's kernel. Job `kernel`: Fedora 45's kernel packages unpacked and
booted in QEMU with KVM (4 processors, 10 GiB), root file system a copy of
the Fedora 45 container, no network, the test file systems on loop devices.
No GPU, no sound, Xvfb with Openbox. SELinux: none in the containers; in
the virtual machine off (`selinux=0`, run 48337217039) or enforcing (run
48362883308: booted `selinux=1 enforcing=0`, Fedora 45's targeted policy
loaded, the root relabelled, the test file systems labelled `data_home_t`,
then enforcing for the whole measurement; section 8.0).

## 7. Kill criteria

From the README, unchanged:

1. Overlay composition cannot be done without root inside TUR's sandbox on
   the image's kernel. **Did not fire on Fedora 45's kernel
   7.3.8-300.fc45, with SELinux disabled (run 48337217039) and with SELinux
   enforcing under Fedora's targeted policy (run 48362883308)** (section
   8.0). As uid 1001 with no capabilities, bubblewrap 0.13.1 (not setuid)
   mounted both overlays, and Wine and two applications ran on them on
   three file systems (8.2, 8.4). Nothing was weakened. The layered command
   line is the plain one option for option: every namespace,
   `--disable-userns`, `--die-with-parent`, `--new-session` and
   `--remount-ro /` are kept. Only the prefix's `--bind` is replaced by
   `--overlay-src`/`--overlay`, twice (`sandbox-layered.txt` against
   `sandbox-plain.txt`). A new user namespace was refused from inside
   (8.6). What "under SELinux" covers: policy 45.28 as Fedora ships it,
   enforcing from 2.3 s after boot to the end; the user, bubblewrap and the
   program inside the sandbox all in `unconfined_u:unconfined_r:unconfined_t`
   (bubblewrap and Wine are `bin_t`, so nothing changes domain); the layers
   labelled `data_home_t`, as a user's `~/.local/share`. TUR has no policy
   module of its own, so this is the product's configuration as the
   repository stands. It shows that the policy does not stop layers; it
   does not show SELinux confining the application, which it does not do
   here. `dontaudit` rules were left in place, so an access the policy
   refuses silently would show only as a failure; none occurred.
   Reservations: the image's kernel is 7.3.3, not 7.3.8; every command line
   run is the form for an application with network access (no
   `--unshare-net`, section 5). On the runner's kernel it worked too (8.1),
   without SELinux.
2. The registry rebase cannot be made reliable on the five applications
   across a real Wine version change. **Did not fire** in run 43551944434:
   all five started and passed their checks after the rebase onto both new
   bases (8.3). One run, one version change, on the runner's kernel in
   November, without SELinux. H3 and H4 have not run on Fedora 45's kernel.

## 8. Results

Three runs, each of one job, on hosted Ubuntu 24.04 runners (4 processors,
15 GB of memory as `free -g` reports it). The tables are `report.py`'s,
shortened; where more than one run has a number, each is given and
labelled.

- **Runner's kernel, 7.0.0-1017-azure**: job `layers`, run 43551944434,
  commit `07ffc99`, 14 November 2026, artifact exp-layers-evidence, 30
  minutes. Fedora containers: Fedora 43's Wine 11.0 and Fedora 45's Wine
  11.20, both Staging builds; bubblewrap 0.13.1. Sections 8.3, 8.5 and 8.7
  are this run only.
- **Fedora 45's kernel, 7.3.8-300.fc45**: job `kernel`, run 48337217039,
  commit `96d3e49`, 9 December 2026, artifact exp-layers-kernel-evidence,
  about 9 minutes. A virtual machine as in section 6, with Fedora 45's Wine
  of the day, **11.23** (Staging), bubblewrap 0.13.1, SELinux disabled.
- **Fedora 45's kernel, SELinux enforcing**: job `kernel`, run 48362883308,
  commit `0c0bfaa`, 9 December 2026, input `selinux: enforcing`, 10
  minutes. The same machine, kernel, Wine and bubblewrap; Fedora 45's
  targeted policy 45.28 enforcing. Labelled "7.3.8, SELinux enforcing".

### 8.0 The virtual machine job

In November the job died 38 seconds into its main step, before QEMU
started, on a `df` of a directory that only the other job makes. Fixed in
`7ac9b42`.

On 9 December it ran to the end on its first attempt. The kernel booted,
the experiment ran its four phases (preflight; h1, 285 s; mini, 172 s;
safety, 11 s) with no harness error, and the machine powered itself off
477 seconds after boot ("tur-vm: finished (status 0)", then "QEMU ended
with status 0"). That is far inside its limits of 50 minutes inside the
machine and 55 minutes for QEMU. Preflight: `overlay_works_unprivileged`
true, with the sandbox's settings `disable_userns` and `ntsync` on;
`/dev/ntsync` present; bubblewrap not setuid; user `tur`, uid 1001;
`getenforce` "Disabled".

Run 48362883308 ran the same four phases with SELinux enforcing: h1
284.8 s, mini 173.5 s, safety 10.7 s, against 284.7, 172.4 and 10.6 s
without; power-off 479 s after boot instead of 477 s (loading the policy
and relabelling took 1.3 s). Enforcing cost no measurable time per phase.
What `selinux.txt`, `selinux-setup.txt`, `avc.txt` and `kmsg.txt` show:

- Booted `selinux=1 enforcing=0`; Fedora 45's targeted policy
  (selinux-policy-targeted 45.28) loaded in 0.1 s; the root file system
  relabelled (`restorecon -RFx -T 0 /`: exit 0, 1.2 s, no output, so
  `restorecon.txt` is empty); the test file systems labelled
  `unconfined_u:object_r:data_home_t:s0`, what `matchpathcon` gives a
  user's `~/.local/share`. Enforcing was switched on at 2.3 s and was
  still on after the last check (`getenforce` Enforcing at both ends; one
  switch in the log, 0 to 1). The harness, user `tur` and, inside the
  sandbox, the program all ran as
  `unconfined_u:unconfined_r:unconfined_t:s0-s0:c0.c1023`.
- A denial made on purpose (`mprotect` of the heap with `PROT_EXEC`,
  forbidden by `selinuxuser_execheap=off`) was refused with `EACCES` at
  2.4 s and again at 479 s, and both denials are in the log. Between them
  the log holds nothing else from SELinux: the audit records' serial
  numbers run from 1 to 56 without a gap; 54 is the switch to enforcing,
  55 and 56 are the two probes. No record was reported lost. The 51
  denials before enforcing (50 distinct, all `permissive=1`, 0.96 to
  2.25 s) are the harness's own set-up: `restorecon`, `runcon`,
  `vm-init.sh` and shell tools in `kernel_t` and `kernel_generic_helper_t`.
- The kernel log is complete this time (610 records from boot). Besides
  the matrix's expected refusals and `EREMOTE` lookups and the in-use
  warnings below: no out-of-memory kill, hung task, or ext4, btrfs or
  overlayfs error; `evm: overlay not supported` (informational) and one
  `clocksource: Watchdog remote CPU 1 read timed out` at 25 s, a virtual
  machine's clock. The 77 sandbox logs all report exit 0, and none
  mentions `Object is remote`, `Invalid argument`, `could not load` or a
  denial.

What the tables do not show, for run 48337217039:

- No out-of-memory kill, hung task, or ext4 or btrfs error, on the console
  or in `vm-dmesg.txt`. That file covers only what came after the matrix,
  because `fsmatrix.py` reads the kernel log with `dmesg --read-clear`. The
  matrix's own kernel lines are on the console and in its table. Harmless
  on the console: the initramfs's `insmod` of an empty module list (the
  three modules it would load are built into Fedora's kernel; inferred from
  `vm.sh`, which skips built-in modules, and the empty "modules in the
  initramfs" line), and "hostname: command not found". The 76 sandbox
  logs all end with exit 0. They hold Wine's usual complaints
  (winemenubuilder, winebth, setupapi) and nothing about the overlay: no
  `Object is remote`, `Invalid argument` or `could not load`.

**overlayfs "in-use" warnings, and one sandbox per layer.** overlayfs warns
"upperdir is in-use as upperdir/workdir of another mount, accessing files
from both mounts will result in undefined behavior" (and the same for
workdir) and mounts anyway. Without SELinux it did so in every matrix row
(the matrix's deliberate second mount of one upper layer), twice at 472 s
(the safety test's deliberate second sandbox, both overlays), and once each
at 156 s and 424 s, which no test asked for: by the clocks' best fit, a
sandbox that mounted a layer just after the previous one on that layer had
ended. Run 48362883308 recorded, before every sandbox on a layer started and
after it ended, which processes still held that layer's sandbox
(`mount-release.jsonl`, 103 looks: 56 starts, 47 ends) and how many
warnings the kernel had logged meanwhile:

| | Count |
|---|---|
| Looks that found a process still holding the layer | 0 of 103; no start had to wait |
| The positive control: the safety test's second sandbox, while the first ran | 2 holders seen, 0 namespaces unreadable |
| Looks with mount namespaces of the user's own that could not be read | 0 in 77, 1 in 25, 2 in 1 (before a start: 1, in 2 of the 56) |
| In-use warnings: the matrix (2.95 to 8.97 s) | 9 pairs, one per mounted row |
| The safety test's deliberate second sandbox (475.0 s) | 4 (both overlays) |
| **Not asked for: 157.1 s** | **1 pair**, during `casefold-in-layer` |

The pair at 157.1 s is the same sandbox as the 156 s pair of the run
without SELinux: the look into the case-folded layer (`lsattr`, `ls`) right
after Wine's first start in it. It began 5 ms after the first-start sandbox
on that layer had ended and lasted 14 ms. The look before it found no
holder, but one namespace of the user's own that it could not read (the
look after Wine's first start had found the same). The 424 s pair (the
second of three 7-Zip checks on btrfs) did not recur; the look before that
check also had one unreadable namespace this time. So once, a layer's
overlay was still mounted when the next sandbox mounted it (by the
previous sandbox, inferred: nothing else mounts a layer), and the look meant to catch that saw nothing, because it was blind to
exactly that namespace. "0 still held" is therefore true only of what the
look could read. Inferred, not established: a sandbox whose last processes
are exiting can no longer be read through `/proc`, and its overlays go a
few milliseconds after bubblewrap has returned (bubblewrap returns when the
program ends, before its pid 1 is gone: `monitor_child`); only one of the
two overlays was still there (2 warnings, not 4). The sandbox did its work
and the stage passed. For `tur-runtime`, one sandbox per layer cannot rest
on bubblewrap having returned or on a scan of `/proc`: it needs a signal
that the sandbox's last process has been reaped, or a test of the mount
itself. Which is reliable was not measured.

### 8.1 overlayfs without privilege, by file system and case folding

In a user namespace, with `userxattr`; then through bubblewrap:

| Arrangement | Runner's kernel 7.0 | Fedora 45's kernel 7.3.8 |
|---|---|---|
| ext4; ext4 with three lower layers; btrfs; lower ext4 and upper btrfs; ext4 with the casefold feature, nothing folded | mounted; bubblewrap works. Fails: renaming a directory of a lower layer (`EXDEV`, as documented without `redirect_dir`); deleting a name given in another case (`ENOENT`) | the same |
| lower, upper and work all folded (one or three lower layers) | mounted; bubblewrap fails, `Object is remote`; almost every operation on a lower file fails (`EREMOTE`) | mounted; **bubblewrap works**. A lower file and directory are found under another case, writing `FILE.TXT` changes `File.txt`, deleting under another case works. Only renaming a directory of a lower layer fails (`EXDEV`) |
| lower and upper folded, work not; lower folded, upper not; upper folded, lower not; folded lower on ext4 with upper on btrfs | refused at mount ("case-sensitive/case-insensitive directory … is inconsistent"), by bubblewrap too | the same |
| a folded directory inside ordinary layers | mounted; every operation inside that directory fails (`EREMOTE`) | the same |

So on the runner's kernel overlayfs and case folding do not mix in any
arrangement tried. On 7.3.8 they mix exactly when every directory of every
layer is folded, which is what the two-overlay design (section 1) gives
drive C:. Section 8.2 shows Wine using it. Copy-up of a 64 MiB file on ext4:
109 to 160 ms on the runner's kernel, 42 to 54 ms on 7.3.8 (different
storage: loop devices in a virtual machine, so not a kernel comparison);
0 ms on btrfs (reflink) on both. A `stat` through the overlay on ext4:
12.3 µs on the first pass, 8.0 µs on the second, 7.7 µs on the lower layer
itself (runner's kernel); 7.9, 5.6 and 4.8 µs (7.3.8). A name that is not
there costs 162 to 166 µs on the folded stack against about 10 µs unfolded
(7.3.8). The runner's kernel showed 222 to 223 µs against 16 to 17 µs. The
startup times in 8.2 do not show it.

7.3.8, SELinux enforcing: every row's outcome was the same as without
SELinux, operation for operation. Copy-up of 64 MiB on ext4 33 to 52 ms;
0 ms on btrfs. A `stat` through the overlay on ext4: 9.9, 5.4 and 4.7 µs; a
missing name on the folded stack 154 µs against about 10 µs. The first
`stat` through the overlay was 1.6 to 2.5 µs slower than without SELinux in
8 of the 9 mounted rows (0.5 µs in the ninth); the second pass and the
lower layer were not. One run each; inferred, not established: labelling
an overlay inode on its first lookup.

### 8.2 H1: prefix against layer

Fedora 45's Wine: 11.20 on the runner's kernel (7.0), 11.23 on Fedora 45's
(7.3.8).

| File system | Kernel | Plain prefix: create (two) | Plain prefix bytes | Layer: create (five) | Layer bytes | Wine's first start in a layer | Layer after it | Copy of a plain prefix | Base unchanged |
|---|---|---|---|---|---|---|---|---|---|
| ext4 | 7.0 | 13.80 s, 13.66 s | 1646.2 MB | 1.5 to 1.9 ms | 320 B (69 632 allocated) | exit 0, 3.61 s | 3.4 MB | 0.64 s, 1653.0 MB | yes |
| ext4 | 7.3.8 | 13.78 s, 13.37 s | 1653.4 MB | 1.2 to 1.4 ms | 320 B (69 632 allocated) | exit 0, 3.49 s | 3.4 MB | 0.63 s, 1660.3 MB | yes |
| ext4 | 7.3.8, SELinux enforcing | 13.75 s, 13.13 s | 1653.4 MB | 1.3 to 1.7 ms | 320 B (69 632 allocated) | exit 0, 3.80 s | 3.4 MB | 0.66 s, 1660.3 MB | yes |
| ext4, drive C: case-folded | 7.0 | 18.43 s, 14.37 s | 1646.2 MB | 3.1 to 3.4 ms | 319 B | **exit 1**: bubblewrap could not mount the overlay (`Invalid argument`); with an unfolded work directory Wine started and failed (`could not load kernel32.dll`, `Object is remote`) | 0 | 0.64 s | yes |
| ext4, drive C: case-folded | 7.3.8 | 14.74 s, 13.40 s | 1653.4 MB | 2.8 to 3.3 ms | 319 B | exit 0, 3.51 s; inside the sandbox `drive_c` carries the folding attribute and `C:\WINDOWS\SYSTEM32\KERNEL32.DLL` is found | 3.4 MB | 1.50 s, 1660.3 MB | yes |
| ext4, drive C: case-folded | 7.3.8, SELinux enforcing | 15.05 s, 12.99 s | 1653.4 MB | 2.8 to 3.3 ms | 319 B | exit 0, 3.66 s; the same two findings inside the sandbox | 3.4 MB | 2.08 s, 1660.3 MB | yes |
| btrfs | 7.0 | 14.42 s, 14.50 s | 1646.2 MB | 1.4 to 1.7 ms | 320 B (8 192 allocated) | exit 0, 3.60 s | 3.4 MB | 0.11 s, 1652.2 MB | yes |
| btrfs | 7.3.8 | 12.26 s, 12.23 s | 1653.4 MB | 1.1 to 1.3 ms | 320 B (8 192 allocated) | exit 0, 3.49 s | 3.4 MB | 0.08 s, 1659.5 MB | yes |
| btrfs | 7.3.8, SELinux enforcing | 12.00 s, 11.93 s | 1653.4 MB | 1.2 to 1.4 ms | 320 B (8 192 allocated) | exit 0, 3.53 s | 3.4 MB | 0.09 s, 1659.5 MB | yes |

`wine cmd /c exit`, six times each, alternating, median. Runner's kernel,
ext4 and btrfs: plain 0.52 s to the program's end, 3.58 s with the Wine
server's exit; layered 0.53 s and 3.60 s. 7.3.8, ext4, case-folded ext4 and
btrfs: plain 0.40 to 0.45 s and 3.46 to 3.50 s; layered 0.41 to 0.44 s and
3.47 to 3.50 s. 7.3.8, SELinux enforcing: plain 0.43 s and 3.48 to 3.49 s;
layered 0.42 to 0.45 s and 3.48 to 3.50 s.

**H1 passes on both kernels**, and on 7.3.8 with SELinux enforcing (layer
under 2 s and under 10 MB, and under 10 MB after Wine's first start, on
ext4). **For a case-folded drive C: it fails on the runner's kernel and
passes on 7.3.8**, with and without SELinux.

### 8.3 H3: registry rebase across a Wine version change

Runner's kernel only. Five applications installed on layers over a base of
Wine 11.0, then rebased onto a base of Wine 11.20 made two ways:

| Onto | Conflicts per application | Stale files dropped | Rebase time | Launch / check after | Wine's complaints |
|---|---|---|---|---|---|
| the old base updated once by `wineboot --update` | 0 | 1 each (`.update-timestamp`) | 1.94 to 2.11 s | pass / pass, all five | none |
| a fresh base | 4 each, the same four: HID and WINEBUS device keys the fresh base no longer has (`change-vs-delete`) | 1 each | 1.93 to 2.08 s | pass / pass, all five | none |

Changes replayed per application: from 41 values (7-Zip) to 4 241 (VLC);
4 noise pairs left to the base each time. Both bases hashed the same before
and after. Wine's own update, for comparison: of the base once, 10.2 s; of
a plain prefix holding 7-Zip, 12.4 s, 1530 MB to 1874 MB; naively of a
layer over the old base, 16.8 s, and the layer grew from 9.2 MB to 1822 MB
(it copied the base up, as section "The answer" predicted).

**Kill criterion 2 did not fire.**

### 8.4 H2: the applications, layered and plain

All eight installers, Wine 11.20, ext4: install, first window and the
functional check passed on layers and on plain prefixes; every uninstall
that ran passed. Own bytes on layers: 5.1 MB (PuTTY) to 201.4 MB (VLC);
plain prefixes 1648 MB to 1844 MB each. The base hashed the same after
every pass (`remove-layered`: old, updated and fresh bases unchanged).
The portable Notepad++ has no uninstaller and is dropped with its layer.

On 7.3.8 (Wine 11.23), only 7-Zip (its own installer) and Notepad++ (NSIS)
ran, on layers over a fresh base, on ext4, case-folded ext4 and btrfs.
Install, first window, functional check and uninstall passed all six
times. Own bytes after installing were 9.3 MB and 25.6 MB on every file
system, as on the runner's kernel. Each file system's base hashed the same
afterwards. Plain prefixes and the other six installers were not run there.
With SELinux enforcing, the same six passed, with the same own bytes, and
each base hashed the same afterwards. **H2 passes on the runner's kernel,
and on 7.3.8, with and without SELinux, for the two applications tried.**

### 8.5 H4: groups and a runtime layer

Runner's kernel only. From Notepad++'s layer, 7-Zip was absent (program and
registry key);
joined (0.68 s, 0 conflicts) 7-Zip ran and its key was there; a value
written while joined survived the separation (0.67 s, 0 conflicts);
separated, 7-Zip was absent again; 7-Zip's layer hashed the same, and both
applications passed their checks. The runtime-layer program failed without
the layer (missing DLL, exit 53), ran with it ("answer 42 version 1.0"),
and failed again after separation. **H4 passes.**

### 8.6 H5: safety

From inside a layered sandbox, as uid 1001 with no capabilities: the base,
the other layer, the own layer and the store had no path; `/oldroot` did
not exist; remount, unmount and a new mount were refused; a new user
namespace was refused (`--disable-userns`); `/usr` and `/` were read-only.
Changing, deleting and creating files in the prefix's view was allowed and
landed in the application's own layer (two whiteouts, three new files, the
registry). The base and the other layer hashed the same afterwards. A
second sandbox on the same layer started while the first ran.

On 7.3.8 all seventeen attempts went the same way: fourteen refused, the
three changes in the view allowed and landing in the own layer (the same
nine entries as on the runner's kernel). The base (1 822 files) and the
other layer hashed the same, and nothing appeared on the host. The second
sandbox on the same layer started there too. The kernel logged that
accessing the layer from both mounts "will result in undefined behavior"
(8.0).

With SELinux enforcing, the same seventeen outcomes, the same nine entries
in the own layer, the base and the other layer unchanged, nothing on the
host. Two probes of SELinux itself (`results.json`, `safety.selinux`): the
program inside the sandbox ran as `unconfined_u:unconfined_r:unconfined_t`,
the user's own domain. Relabelling a base file through the view
(`setfattr -n security.selinux` on `C:\windows\system.ini`, to
`user_tmp_t`) was allowed: the file was
copied up into the application's layer with the new label, and the base's
file kept `data_home_t`. The boundary held, but by overlayfs's copy-up and
the base having no path in the sandbox, not by SELinux, which permits the
user's own domain to relabel its own files. **H5 passes on both kernels**,
with SELinux off and enforcing.

### 8.7 Ten applications, identical files, snapshots, reset, trial layers

Runner's kernel only. Ten applications (eight installers and second copies
of two) on layers:
2 020 MB in all, base included (1 646 MB). The same as plain prefixes:
16 805 MB. Identical files across the layers: one content-addressed store
would save 34.5 MB of 373 MB. A snapshot took 0.02 s and a rollback
0.03 s, after which Notepad++ passed its check; a trial layer over 7-Zip
passed its check and left the application's layer unchanged; a reset took
0.01 s; the base hashed the same afterwards.

## 9. What tur-runtime and the autopilot would need

This is a description, not a change; `services/` is untouched. It assumes
the kill criteria do not fire.

**tur-runtime**

| Area | Today | With layers |
|---|---|---|
| Layout (`paths.rs`) | `prefixes/<app-id>/prefix`, `home` | `bases/<base-id>/{root,c}`, `layers/<id>/{root,c,work-root,work-c,home,regdelta}`; a layer's record names what lies below it |
| Sandbox (`sandbox.rs`) | `MountKind::ReadWrite` for the prefix, at its host path | A mount kind for an overlay (`--overlay-src … --overlay …`), twice; fixed paths inside the sandbox for the prefix and the home; bubblewrap 0.11 or later, not setuid, checked by the host probe. The boundary tests that read the arguments back gain: no lower layer is ever mounted writable, and the only upper layer is the application's own |
| `prefix create` | `wineboot --init`, tens of seconds | Make four directories and a record. The base is made once per Wine build (`wineboot --init` as today, then sealed and hashed), on first need or ahead of it |
| `prefix verify`, `repair` | Checks; `wineboot --update` | The base's hash against its record; a repair is "write the registry again from the record, drop stale files". A damaged base is rebuilt without touching any application |
| `back up`, `restore`, `reset` | `tar` of 1.3 GB and more | The layer only. A reset empties the layer and keeps the home |
| `migrate` (`prefix.rs`) | Backup, then `wineboot --update` in the prefix | Snapshot of the layer, then the rebase; refused, with the list, when conflicts exceed what policy allows. `wineboot --update` must never run in a layer (section "The answer") |
| Registry (`winreg.rs`) | Reads uninstall entries | Also: write, diff, replay. The record is written when the sandbox ends, by the supervisor's parent, outside the sandbox |
| Launch plan | Version mismatch is refused (`TUR-WINDOWS-PREFIX-006`) | A layer on an older base is rebased first (a plan step, visible in `--dry-run`), then started |
| Metadata schema | `runtime_version` | Plus the base's identifier and digest, what lies below, the state of the record |
| Concurrency | Not addressed: two launches of one application are two sandboxes and two Wine servers on one prefix | Must be addressed: one sandbox per layer at a time; a second program of the same application has to be started inside the first sandbox. Section 8.6 records what overlayfs does when it is not; section 8.0, that a layer's overlay can outlive the previous sandbox's bubblewrap by milliseconds |
| Application record | Host paths into the prefix | Paths relative to drive C:, resolved through the layers |

**The autopilot** (`autopilot_run.rs`, `CopyTrials`): a trial is today a
copy of the prefix and home (`cp -a --reflink=always`, falling back to a
full copy on ext4, which is what TUR's root is). With layers a trial is an
empty layer over the base and the application's layer, which is then a
read-only lower layer: nothing is copied on any file system, and "the real
prefix is byte for byte what it was" holds by construction instead of by
fingerprint. The `drive-c-case-folding` remedy, which rebuilds drive C:,
becomes a different question (a folded base is another base).

**The installer and the image**: nothing, for layers as such. A base could
later be shipped in the image, built when the image is built (section 10,
decision 5).

## 10. Proposed decision text, and what the owner has to decide

No numbered ADR is written (house rule). If the results support it, this is
the text proposed for one:

> **Windows applications run on layers.** A Windows application's Wine
> prefix is composed at launch from a read-only base layer, one per Wine
> build, zero or more read-only shared layers, and the application's own
> writable layer, with overlayfs mounted by bubblewrap inside the sandbox's
> user namespace. Drive C: is composed separately from the rest of the
> prefix. Every sandbox sees its prefix and its home at the same two paths.
> The sandbox is otherwise unchanged; no privilege and no helper is added.
> A layer records what it changed in the registry. When the base changes,
> or what lies below a layer changes, the layer's registry is rebuilt from
> that record on the new registry (a three-way rebase); conflicts are
> listed, settled for the application, and block the operation above a
> threshold. Wine's own prefix update is run on the base only, never in a
> layer. Applications see each other only when the person, or the
> catalogue with the person's consent, puts them in one group; a group is a
> stacking order, not a shared writable prefix. One prefix per application
> (specification §12.2) is kept in meaning: one writable layer per
> application.

Decisions that are the owner's, whatever the numbers:

1. **Default or option.** Layers for every new Windows application, or
   behind a flag until they have been used on the image.
2. **The new base: updated or fresh.** Updating the old base once with
   Wine keeps the machine's identity values (an application that bound a
   licence to them keeps working) and keeps whatever old Wine versions left
   behind. A fresh base is clean and loses them. Both are measured (8.3).
3. **Conflict policy.** The application wins and it is listed (the
   prototype's default), or the launch stops and asks.
4. **Groups.** Who decides that two applications belong together: the
   person, the catalogue, or an installer that looks for another
   application; and whether "everything installed is simply there" should
   ever mean one group for everything, which gives up the isolation between
   applications that one-prefix-per-application exists for.
5. **A base in the image.** Building the base when the image is built and
   shipping it under `/usr` would make the first Windows application start
   as fast as the tenth and tie the base to the image's rollback. It needs
   an answer to prefix ownership and the per-user profile directory, and
   was not tried.
6. **Case folding.** If overlayfs over folded directories works on 7.3
   only in the two-overlay arrangement, `--casefold` stays possible; it is
   still off by default for the reasons of `windows-runtime-3`.

Order of adoption proposed, each step useful alone and each reversible:

1. Fixed paths inside the sandbox for the prefix and the home (no change in
   behaviour; makes a prefix relocatable).
2. Trial layers for the autopilot (the largest saving on ext4, where a
   trial is a full copy today; the real prefix can stay a plain one, used
   as the lower layer).
3. Base and application layers for new installations, behind a flag;
   existing prefixes untouched.
4. The registry record and the rebase; migration by rebase.
5. Groups and runtime layers.
6. A content-addressed store, only if 8.7 shows it would save enough to
   matter.

## 11. Limits

- **SELinux enforcing: one run, Fedora's targeted policy, the user's own
  domain.** Run 48362883308 covers policy 45.28 as Fedora ships it, the
  application in the desktop user's `unconfined_t` (TUR has no policy
  module, so this is how `tur-runtime`'s applications run today), layers
  labelled `data_home_t`, and `dontaudit` rules in place (a silently
  refused access would show only as a failure; none did). It does not
  cover a confined domain for bubblewrap or Wine, should TUR ever write
  one; layers under another label (a base shipped under `/usr`, decision
  5); or a later policy. The containers had no SELinux.
- **One sandbox per layer is not settled.** The look for a sandbox still
  holding a layer cannot see into a mount namespace it cannot read, and
  once the kernel showed a layer's overlay still mounted when the look had
  found nothing (8.0). No reliable release signal was measured.
- **What would have to run next**, before `tur-runtime` uses layers: H3
  and H4 on 7.3 (`vm-inner.sh` runs only four phases, so a harness change);
  the layered sandbox with `--unshare-net`; the image's kernel 7.3.3, or
  the image itself; a release signal for one sandbox per layer.
- Not the TUR image: no Plasma, no real disk (loop devices in the virtual
  machine), no fscrypt.
- Fedora 45's kernel was measured at 7.3.8-300.fc45, the package of the
  day. The image's is 7.3.3-300.fc45, which was not measured.
- What ran on Fedora 45's kernel, in both runs, was the virtual machine
  job's scope only:
  preflight, the file-system matrix, H1, 7-Zip and Notepad++ on layers on
  three file systems (no plain prefixes), and H5. The registry rebase (H3),
  groups (H4), the other six installers, `wineboot --update` and the
  ten-application comparison ran only on the runner's kernel, in November,
  with Wine 11.20. The virtual machine had Wine 11.23. `vm-inner.sh` runs
  only those four phases, so running H3 or H4 on 7.3 needs a harness
  change.
- Every run's sandbox is the form for an application with network
  access. The layered sandbox with `--unshare-net` was not run.
- One run on the runner's kernel; two on 7.3.8, one without SELinux and
  one enforcing.
- The old Wine is Fedora 43's (11.0 on the day), the new one Fedora 45's.
  One version change, one direction. A rebase back (an image rollback) is
  exercised only in the registry module's own test.
- Five applications, eight installers, one window and one function each, no
  .NET, no Microsoft redistributable, no game, no launcher, no GPU.
- Applications are not running while their base changes; a rebase is not
  interrupted on purpose (no crash-consistency test); two sandboxes on one
  layer are probed once, not explored (the kernel warns of undefined
  behaviour, 8.0).
- Value comparison is textual. A value Wine would write differently in
  another version (it has not changed its format in years) would read as
  changed. Case-insensitive comparison of names uses Python's lower-casing,
  not Wine's table; they differ for a few characters outside ASCII.
- Start-up is measured warm. Lookups through overlayfs are measured with
  2 000 files, not with a real application's tree on a cold cache.
- `Z:` is still the sandbox's root, as today.

## 12. Prior art

A web search on 9 December 2026 (documentation, source, issue trackers,
wine-devel, kernel lists; some wine-devel and lore pages refused automated
reading, so replies there are known only from search snippets). "Read"
means the page or source was read; "snippet" means only a search result
was seen. A search that finds nothing is not proof that nothing exists.

| Work | What it does | How it differs from this experiment | Source |
|---|---|---|---|
| Wine RFC "Reducing prefix size with FUSE OverlayFS" (R. Bernon, CodeWeavers, March 2020) | `WINEPREFIX_OVERLAYS`: wineserver mounts fuse-overlayfs over `drive_c` only, lower layers such as a default prefix's `drive_c`; registry moved into `drive_c/.wine`; prefix updates disabled with overlays because the registry is copied up | FUSE, mounted by Wine; `drive_c` only (the whole prefix would change the inode and device wineserver identifies it by); no rebase. Not merged, as far as found (read, cover letter) | [patch 182314](https://source.winehq.org/patches/data/182314) |
| Proton issues #1011 (2018) and #4093 | A user's fuse-overlayfs layered prefix prototype; Valve in 2020: "working on this", with symlinks | Prototype and plan; no unprivileged kernel overlay, no registry handling (read) | [#1011](https://github.com/ValveSoftware/Proton/issues/1011), [#4093](https://github.com/ValveSoftware/Proton/issues/4093) |
| Proton's `proton` script | A game's prefix is a copy of `default_pfx`, Wine's builtin DLLs symlinked into Proton's files; registry copied once, then targeted per-version fixes (`upgrade_pfx`) | A copy per game, shared DLLs by symlink; no overlay, no record of an application's registry changes, no merge (read, proton_9.0) | [proton](https://github.com/ValveSoftware/Proton/blob/proton_9.0/proton) |
| CrossOver published bottles and stub bottles | Each user's stub bottle holds the user's changes and symbolic links into an administrator's published bottle; "Update Published Bottle", with hooks before and after a stub is updated | Symlinks, not an overlay; how a stub's registry is carried over an update is not documented (read, documentation) | [Linux](https://support.codeweavers.com/advanced-crossover-linux-configuration), [Mac](https://support.codeweavers.com/advanced-crossover-mac-configuration) |
| Bottles | Templates: a full copy (`copytree`) of a fresh prefix; versioning: FVS2 deduplicated snapshots of one bottle; `regdiff-rs`: two-way `.reg` diff | Copies and snapshots, nothing shared between bottles at run time; no three-way merge (read, source) | [template.py](https://github.com/bottlesdevs/Bottles/blob/main/bottles/backend/managers/template.py), [regdiff-rs](https://github.com/bottlesdevs/regdiff-rs) |
| Wine bug 55029, reflink patches (A. Xu, 2021–2022) | Avoid copying system files into new prefixes; open; "We do want to do this, but it's unlikely we'll use reflinks" (Z. Figura, September 2026); the reflink series was never merged | Upstream Wine has no shared base today (read) | [bug 55029](https://bugs.winehq.org/show_bug.cgi?id=55029) |
| erosanix `mkWindowsApp` (NixOS) | Three layers, a Windows layer (an initialised prefix), an application layer and a writable layer, joined with unionfs-fuse; a new Wine means a new Windows layer; registry kept only on request | FUSE, no sandbox; no rebase: the layers are rebuilt (read, source) | [mkwindowsapp](https://github.com/emmanuelrosa/erosanix/tree/master/pkgs/mkwindowsapp) |
| **nix-overlayfs** (conroy-cheers) and krokosik's fork, PR #9 "Three-way registry merge" (merged 26 November 2026) | A base prefix layer, shared module layers and a writable layer per application, mounted with overlayfs in unprivileged user and mount namespaces (`unshare`), falling back to fuse-overlayfs; per value three-way merge of `system.reg`, `user.reg`, `userdef.reg` against a recorded base, so a rebuilt layer's changes reach existing users while the user's changes are kept; journalled | **The closest work.** Same shape and an equivalent registry rule. Differs: Nix-built layers; `unshare`, not bubblewrap inside the application's sandbox; the whole prefix in one overlay, no case-folded drive C:; Wine version changes and changed DLLs below a layer are not described; no measurements published that we found (read) | [nix-overlayfs](https://github.com/conroy-cheers/nix-overlayfs), [PR #9](https://github.com/krokosik/nix-overlayfs/pull/9) |
| batocera-ES-onArch "userPrefix"; q4wine issue #136 | A fuse plus overlay prefix over a shared library prefix; a request for fuse-overlayfs prefixes (not implemented) | FUSE or a request; no sandbox, no rebase (read) | [batocera](https://gb609.github.io/batocera-ES-onArch/version/main/user/files/emulationstation-wine.html), [q4wine #136](https://github.com/brezerk/q4wine/issues/136) |
| Linux 5.11: unprivileged overlayfs (M. Szeredi); `userxattr` | overlayfs mountable in a user namespace; `userxattr` keeps marks in `user.overlay.*` and turns `redirect_dir` and `metacopy` off. A bug kept it from working under SELinux until 5.13 | The mechanism this experiment uses (read) | [5.11 pull](https://lkml.iu.edu/2012.2/01416.html), [overlayfs.rst](https://docs.kernel.org/filesystems/overlayfs.html), [Red Hat, 2021](https://www.redhat.com/en/blog/podman-rootless-overlay) |
| bubblewrap 0.11.0 (30 October 2024) | `--overlay`, `--tmp-overlay`, `--ro-overlay`, `--overlay-src`; refused when setuid | The mechanism this experiment uses (read) | [NEWS](https://github.com/containers/bubblewrap/blob/main/NEWS.md) |
| Linux 6.18: overlayfs over case-folded layers (A. Almeida, Igalia); 6.13: case-folded tmpfs | All directories of all layers folded alike, or none; a mismatch gives `ESTALE` or `EREMOTE` on lookup. The tmpfs series names Wine in Flatpak-like sandboxes as its use; the overlayfs series names container tools | The kernel rule section "The answer" read from source; using it with Wine is not shown there (read) | [6.18 pull](https://lkml.iu.edu/hypermail/linux/kernel/2509.3/04950.html), [series v5](https://patchew.org/linux/20250814-tonyk-overlayfs-v5-0-c5b80a909cbd@igalia.com), [tmpfs](https://lkml.indiana.edu/2408.2/10541.html) |

Not found: any use of bubblewrap's `--overlay` for a Wine prefix (one
project, Bubblewine, could not be read); a prefix's root and its drive C:
as two overlays so that drive C: can be case-folded; layering in Lutris,
Heroic, umu-launcher, winetricks, Flatpak'd Wine, Whisky or Phoenicis (their
source was not read); how CrossOver carries a stub's registry over an
update; a Wine-version update done by rebasing layers rather than by
`wineboot --update`; published measurements of any of the above.

**Assessment.** Known practice: a shared read-only prefix with a thin
per-application layer (the 2020 Wine RFC, erosanix, nix-overlayfs,
CrossOver's stubs with symlinks); unprivileged overlayfs and bubblewrap's
overlay options themselves; a three-way registry merge against a recorded
base (nix-overlayfs, published twelve days after run 43551944434 measured
this experiment's rebase; neither can claim the idea from the other's
record). New as far as this search shows, in combination or in
measurement: the overlays mounted by bubblewrap inside the application's
own sandbox, with no FUSE, no helper and no option of the sandbox
weakened, its boundary tested from inside; a case-folded drive C: as its
own overlay, working on 7.3.8; a Wine version change carried by rebasing
layers onto a new base, with five applications passing afterwards; and
measured numbers for all of it, on Fedora 45's kernel with SELinux
enforcing. Confidence: high that the layered prefix and the three-way merge
are not new; moderate that the combination is, since the search covered
the main tools and lists but read the source of only some. One loose end
the search raised: overlayfs has accepted case-folded layers since 6.18,
so the runner's 7.0 kernel failing them (8.1) is not explained by its
version; unexplained.
