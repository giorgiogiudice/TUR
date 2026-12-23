<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# TUR Network: assessment of the existing project

> **Status: a reading of the repository, 23 December 2026.** The existing
> project was read at commit `4aa89cd` (`main`). Nothing was built, run or
> changed for this report. Every `path:line` below was opened and checked at
> that commit; a claim that could not be checked is marked *not checked*.
> The network code itself is on branch `feat/tur-network` and is described in
> [tur-network.md](../architecture/tur-network.md), not here.

This is deliverable A of the owner's brief for TUR Network: what TUR is
today, as it bears on a peer-to-peer layer; which existing pieces support
it; what the brief assumes and the project does not have; and which
decisions of the project need a second look before the layer can go into the
system.

Related documents:

- design: [tur-network.md](../architecture/tur-network.md)
- proposed decision: [ADR-0030](../adr/0030-tur-network.md)
- roadmap: [tur-network-roadmap.md](../architecture/tur-network-roadmap.md)
- technology evaluation:
  [tur-network-technology-evaluation.md](tur-network-technology-evaluation.md)
- threat model:
  [tur-network-threat-model.md](../architecture/tur-network-threat-model.md)

## 1. Summary

1. **TUR has no peer-to-peer code on `main`.** No node identity, pairing,
   discovery, content addressing, synchronisation or WebAssembly runtime
   exists there. No lockfile names `quinn`, `libp2p`, `iroh`, `snow`,
   `ed25519`, `x25519`, `wasmtime`, `blake3`, `landlock` or `seccompiler`.
2. **TUR has no system service of its own that other programs call.** The
   only bus name served by Rust code is `org.tur.Agent1`, on the session bus.
   The system interfaces `org.tur.Storage1`, `Update1`, `Apps1` and `Device1`
   are XML files marked as proposals.
3. **TUR has no asynchronous Rust on the desktop side.** `tokio` and `hyper`
   are in one lockfile only, that of the report receiver, which is a server
   and not part of the image.
4. **P@x performs nothing above class 1**, and the trusted confirmation
   screen its design asks for does not exist. P@x therefore cannot approve a
   pairing, a share or a payment, and must not be given a way to.
5. **The pattern a network component needs does exist:** a standalone Rust
   program with its own workspace, a `--json` command line, an error-code
   registry, a schema, a user unit that runs only when switched on, and a
   socket under `/run/tur/` for requests.
6. **The smallest change that supports the pillar is small.** One new
   directory under `services/`, one schema, one experiment workflow. No
   existing component changes. Section 6 lists it.

## 2. The architecture as it is

### 2.1 Layout

The top-level layout is the table in `AGENTS.md:186-198`: `image/`,
`crates/`, `services/`, `installer/`, `desktop/`, `schemas/`, `tests/`,
`scripts/`, `docs/`. There is no root Cargo workspace. "Each Rust component
is its own Cargo workspace … and depends on shared code by path"
(`AGENTS.md:200-202`; decision in `docs/adr/0005-languages-and-workspace.md:35-37`).
ADR-0005 calls a single workspace "the likely end state"
(`docs/adr/0005-languages-and-workspace.md:45-48`).

`crates/` holds one library, `tur-core`, which has no dependencies and
defines the error-code vocabulary (`crates/tur-core/src/lib.rs:3-6`). Its
`Family` enum is closed and already has `Network` and `Security`
(`crates/tur-core/src/error_code.rs:19-58`).

### 2.2 The programs and how they run

`services/` holds thirteen Rust components. The image installs twelve
programs from them and the installer core (`image/programs.tsv:15-27`);
`tur-pax-a11y` is not in that list.

| Program | What it is | How it runs today |
|---|---|---|
| `tur-boot-health` | Judges a boot; makes a fallback permanent | Root, started by system units. No third-party crates, on purpose (`services/tur-boot-health/Cargo.toml:23-27`) |
| `tur-diag` | Diagnostics, problem reports, self-healing | Command line; a root oneshot on a timer; a socket for requests ([self-healing.md](../architecture/self-healing.md)) |
| `tur-pax` | P@x: policy engine, task loop, session service | A user unit started by the session bus when `org.tur.Agent1` is first called; not enabled, not wanted by anything (`services/tur-pax/units/tur-pax.service:3-8`) |
| `tur-ai-local` | Local models | A command-line supervisor of `llama-server`; no systemd unit yet (`docs/architecture/local-ai.md:269-270`) |
| `tur-apps`, `tur-catalogue`, `tur-runtime`, `tur-device`, `tur-storage`, `tur-update`, `tur-pax-memory`, `tur-pax-providers` | Application install, routing, the Windows runtime, the device inventory, storage policy, update policy, P@x's memory and providers | Command lines run by whoever calls them; no daemon |

Two facts follow. First, apart from boot health and healing, **every TUR
program runs as the person who started it**. Second, **TUR has no resident
service at all**: self-healing chose a timer over a resident process on
purpose ([self-healing.md](../architecture/self-healing.md), section 2). A
network daemon would be the first long-running TUR process.

The desktop programs (`tur-centre`, `tur-settings`, P@x's window) "are not
in the image yet" (`image/README.md:66-68`).

### 2.3 Interfaces between programs

The specification says "Prefer D-Bus for system services and documented
command-line interfaces for diagnostics and automation"
(`docs/architecture/specification.md:1150`). What exists:

| Interface | Where | State |
|---|---|---|
| `org.tur.Agent1` | `services/tur-pax/interfaces/org.tur.Agent1.xml` | Implemented, session bus, same-user callers only (`docs/architecture/pax-service.md:263-272`) |
| `org.tur.Settings1`, `org.tur.Addressable1`, `org.tur.PaxUi1`, `org.tur.PaxOverlay1` | `desktop/apps/*/dbus/` | Implemented in C++ |
| `org.tur.Storage1`, `Update1`, `Apps1`, `Device1` | `services/*/dbus/` | Proposed; each file says no service implements it (for example `services/tur-device-manager/dbus/org.tur.Device1.xml:8`, `services/tur-storage/dbus/org.tur.Storage1.xml:7`) |
| JSON lines over a Unix socket | `/run/tur/heal.socket`, mode 0666, one process per connection, at most four (`image/rootfs/usr/lib/systemd/system/tur-heal-request.socket:17-21`) | Implemented |
| Loopback HTTP | `tur-ai-local` on `127.0.0.1:39281` (`services/tur-ai-local/src/engine.rs:34`) | Implemented |
| Command line with `--json` | Every component | How P@x performs most tools |

`tur-pax` speaks D-Bus through its own code, not a crate. `zbus` was
considered and not used: it "is asynchronous and brings its own runtime
(`zruntime`) or Tokio, plus some twenty crates", and a dependency of
`tur-pax` "lands in five more lockfiles"
(`docs/architecture/pax-service.md:558-564`). The same document says "An
owner may prefer zbus" (`:577`). The project's own D-Bus code has no file
descriptor passing and "has not been run against dbus-broker, which Fedora
uses" (`:568-577`).

### 2.4 Security as built

- **P@x's sandbox** is bubblewrap with the user, IPC, PID, UTS and network
  namespaces unshared and `prlimit` limits
  (`services/tur-pax/src/sandbox.rs:818-856`). "There is no network option
  in this release" (`:28`). The default limits are 20 s of wall time, 10 s
  of processor time, 4 GiB of address space and 128 processes (`:651-663`).
- **The Windows runtime's sandbox** shares the network by default, has no
  seccomp filter and sets no resource limits
  (`docs/architecture/runtime-manager.md:612-617`). seccomp and Landlock are
  named in the specification (`docs/architecture/specification.md:981`) and
  "are not built".
- **Action classes 0 to 4** exist (`services/tur-pax/src/class.rs:22-33`).
  The task loop performs a tool only when the decision is allow and the
  class is at most 1 (`services/tur-pax/src/orchestrator.rs:1327`, `:1520`).
- **Secrets** are kept in the desktop's password store, "never written to a
  file by this crate" (`services/tur-pax/src/keyring.rs:6-12`). The same
  file says what that is worth: "every program running as the person can
  ask the password store for the item directly" (`:21-28`). It was tested
  against gnome-keyring, not KWallet (`:35-38`).
- **Privilege.** No unit in the tree sets `User=`, `DynamicUser=` or
  `ProtectSystem=`, there is no `sysusers.d` file, and no unit sets
  `MemoryMax`, `CPUQuota` or `TasksMax` (searched over every `.service`,
  `.socket` and `.slice` file). The only polkit action is the installer's,
  on the live medium (`installer/iso/rootfs/usr/share/polkit-1/`).
- **P@x and the firewall.** `firewalld`, `nftables` and every unit whose
  name begins with `tur-` are protected targets of the policy engine
  (`services/tur-pax/src/action.rs:1016-1024`, `:1240-1243`).

### 2.5 Networking, identity and storage today

- NetworkManager, firewalld, nftables, Avahi and wireguard-tools are in the
  image as Fedora packages (`docs/dependencies/image-licences.csv`). TUR
  configures none of them. `tur-update` has an input model for network
  state and nothing that reads it: "Nothing in this slice measures them on
  a live machine" (`services/tur-update/src/conditions.rs:7-11`).
- The default firewall zone is Fedora Workstation's; a zone of TUR's own is
  recorded as a follow-up (`tests/image/marks-allowlist.tsv:49-50`). What
  that zone opens in a built image was *not checked*.
- A computer has no TUR identity. `/etc/machine-id` is used as a salt for
  hashing hardware identifiers, which the project treats as personal data
  (`services/tur-device-manager/src/ids.rs:10-16`). Accounts are ordinary
  Linux users.
- `tur-storage` is the policy for mounting local volumes. "Nothing in this
  component mounts, unmounts, formats or writes to a device, and no D-Bus
  service exists yet" (`docs/architecture/storage.md:6-7`). It is not a
  store for peer data, and nothing else is.
- Local AI refuses any address that is not loopback unless
  `--allow-network` is given (`services/tur-ai-local/src/engine.rs:133-143`).
  A provider's `base_url` must be https; "http is accepted for a loopback
  host only" (`services/tur-pax-providers/src/config.rs:324`).

### 2.6 Build, tests and CI

- Nothing is compiled on a development machine (`AGENTS.md:123-130`). CI is
  the only compiler. The toolchain is Rust 1.99.1 (`rust-toolchain.toml:2`).
- Programs for the image are compiled in a build stage: one step with
  network access fetches the crates the lockfiles name, and the build runs
  with no network (`image/Containerfile:61-69`). Each program must answer
  `--version` in the finished image or the build fails
  (`image/Containerfile:152-154`).
- Crate licences are held against an allow-list in the `image` workflow:
  fourteen permissive licences (`scripts/sbom-programs.py:55-70`) and one
  exception, `LLVM-exception` (`:71`, used at `:120-122`). A licence that is
  not listed "stops the build until somebody has read the licence and added
  it" (`:26-28`). There is no cargo-deny, cargo-vet or cargo-audit; ADR-0005
  lists "a licence and advisory check over each lockfile" as still to be
  added (`docs/adr/0005-languages-and-workspace.md:59-60`).
- The integration tests are QEMU boots (`tests/boot`, `tests/iso`) and P@x
  scenarios with a real sandbox (`tests/pax`). **No test in the repository
  starts more than one machine or builds a network between processes.**
- The CI limits are binding and tight: at most two agents pushing, at most
  about five runs queued or running, heavy jobs by hand and one at a time,
  nothing scheduled (`AGENTS.md:159-184`). "Tests that need real hardware
  are recorded as **not run** until a hardware runner exists"
  (`AGENTS.md:183-184`).

## 3. Existing pieces that support the pillar

| # | Piece | Where | What it gives the network layer |
|---|---|---|---|
| 1 | The component template | Any service, for example `services/tur-storage/` | Own workspace, `--json` command line, `codes.rs` registry, schema, tests in CI |
| 2 | Error codes with a `Network` family | `crates/tur-core/src/error_code.rs:34-35` | `TUR-NETWORK-*` codes without changing `tur-core` |
| 3 | "Nothing runs until switched on" as a user unit | `services/tur-pax/units/tur-pax.service:3-8` | The pattern for a per-user daemon that does not exist while the feature is off |
| 4 | The request socket and P@x's `request` adapter | `services/tur-pax/src/adapter.rs:12-17`, `:206-207` | The one route by which P@x can ask a service for something. P@x's sandbox has no session bus and no loopback network (`docs/architecture/local-ai.md:229-232`), so a socket under `/run/tur/` is the route that works today |
| 5 | Reviewed cryptographic crates | `ring`, `rustls`, `sha2`, `zeroize`, `subtle` in most lockfiles; `chacha20poly1305` in the receiver's | Ed25519, HMAC and SHA-256 with no new dependency |
| 6 | The provider layer's `openai-chat` family | `services/tur-pax-providers/src/model.rs:42-46` | A peer that serves a model can be reached as one more OpenAI-compatible address, through a loopback proxy |
| 7 | Battery and metered-network policy | `services/tur-update/src/conditions.rs:128-142` (50 % automatic, 20 % requested) | A model for "do not contribute on battery"; the readers are missing |
| 8 | The experiment track | [frontier.md](../frontier.md), "Rules for experiments" | A home for work that may fail, outside the image, with a kill criterion |
| 9 | The Settings registry | `desktop/apps/tur-settings/registry/org.tur.Settings.json` | A place to add a page; addresses are permanent |
| 10 | The rule against silent traffic | [desktop-experience.md](../architecture/desktop-experience.md), section 12.3 | The network layer's "nothing contacts anybody until switched on" is the project's rule already |

## 4. What the brief assumes and the project does not have

| # | Assumed by the brief | State in the repository |
|---|---|---|
| 1 | A node identity, pairing, a trust list, revocation, discovery | Absent on `main`. A first implementation is on `feat/tur-network` ([tur-network.md](../architecture/tur-network.md), section 4) |
| 2 | A daemon "independent from the desktop environment" with privileged and unprivileged parts | No resident TUR service, no service user, no privilege separation pattern to copy |
| 3 | "Handle network configuration" | No TUR code calls NetworkManager or firewalld |
| 4 | A firewall rule for a listening port | No TUR firewall zone; no code that changes the firewall |
| 5 | A trusted way for a person to confirm a sensitive act | Not built. "The design wants the loosening acts … confirmed on a trusted screen by a separate component; neither exists" (`docs/architecture/pax-service.md:279-281`) |
| 6 | Per-application permissions ("applications should request only the capabilities they need") | No general permission schema for applications; local AI's per-application permission is not built (`docs/architecture/local-ai.md:233-235`) |
| 7 | Isolation for remote workloads: seccomp, Landlock, cgroup limits | Not built anywhere in the project |
| 8 | Resource monitoring: battery, thermal, metered network, foreground use | Decision logic exists for updates; nothing gathers the values. Thermal: absent |
| 9 | Key storage that survives a compromised user session (TPM, sealed credentials) | No use of the TPM or of systemd credentials |
| 10 | A store for content, a sync engine, a WebAssembly runtime | Absent |
| 11 | A test with several machines and a network between them | Absent |
| 12 | A dashboard in the desktop | Settings has three working pages and seventeen planned ones; none is for this. The desktop programs are not in the image |
| 13 | Independent computers on different networks to test with | The project has CI runners only, and no hardware runner |

## 5. Decisions that need a second look

None of these is changed by this report. Each is a place where the pillar
meets a decision the project made for other reasons.

| # | Topic | The project today | Why the pillar touches it | Handling proposed in [ADR-0030](../adr/0030-tur-network.md) |
|---|---|---|---|---|
| 1 | **A resident service** | None. Timers and command lines | A node must hold connections | A per-user daemon as a user unit, started only when participation is on. A system service is a later record |
| 2 | **A service user and sealed keys** | No `User=`, no `sysusers.d`, no TPM use | A node that runs before login, or for every account, needs them | Not in stage 1. The node key is a file of mode 0600 in the person's state directory |
| 3 | **Secrets in a file** | P@x's key is never in a file (`services/tur-pax/src/keyring.rs:6-12`) | A daemon cannot wait for a password store to be unlocked | A file is chosen for the node key. The protection is the same as the password store's against other programs of the same person, by that file's own account (`:21-28`). This is a new precedent and is named as one |
| 4 | **A TUR firewall zone** | Follow-up only (`tests/image/marks-allowlist.tsv:49-50`) | A node that accepts connections needs an open port | `listen` is off by default. A zone and polkit rule come with the system-service record |
| 5 | **The trusted confirmation screen** | Not built | Pairing, sharing and spending are exactly the acts it is for | P@x gets read-only tools for the network. Pairing and every loosening act are done by the person, through the command line or the Settings page, never by a P@x tool |
| 6 | **The licence allow-list and `wasmtime`** | Fourteen licences and the exception `LLVM-exception` (`scripts/sbom-programs.py:55-71`) | `wasmtime`, `cranelift-*` and others are `Apache-2.0 WITH LLVM-exception` only | **Not an obstacle, and not a decision.** The check accepts that string: `Apache-2.0` is listed and `WITH LLVM-exception` is an allowed exception (`:120-122`). Two smaller things remain. `docs/dependencies/licence-review.md` does not mention the exception, so the review should record it when compute work starts. And `wasmtime` with its default features brings in a crate under MPL-2.0 (`option-ext`), which the check refuses, so the minimal feature set is required (technology evaluation, sections 0.2 and 6.1; not confirmed by Cargo in CI yet) |
| 7 | **"Devices"** | Means local hardware everywhere; `tur.devices` is the Settings address of the device centre ([desktop-experience.md](../architecture/desktop-experience.md), section 11.4) | The common word for "my other computers" is "devices" | The vocabulary is **node** and **peer**. No page, address, tool or text of this pillar uses "device" |
| 8 | **tokio on a person's computer** | Only in the report receiver | Every QUIC library in Rust needs an asynchronous runtime | Confined to `tur-networkd`, which has its own workspace and lockfile. The core has none. No other component may depend on the daemon |
| 9 | **D-Bus without a crate** | `tur-pax` has its own; `zbus` rejected for it | The desktop will want `org.tur.Network1` | The first interface is a Unix socket with JSON lines. D-Bus comes when the Settings page needs it; with tokio already in the daemon, the reasons against `zbus` weigh less there |
| 10 | **The `Network` error family** | Used by self-healing for the system's own networking (`TUR-NETWORK-TIME-001`, `TUR-NETWORK-RESOLVER-001`; [self-healing.md](../architecture/self-healing.md), section 3) | TUR Network's codes are `TUR-NETWORK-NODE-*`, `-PEER-*`, `-PAIR-*`, `-WIRE-*`, `-MSG-*` | The topics do not collide. A person may still confuse "the network is down" with "TUR Network". Raised as a naming point, not changed |
| 11 | **No licence or advisory check on lockfiles** | Listed as "to be added" (`docs/adr/0005-languages-and-workspace.md:59-60`) | The transport's advisories are published on GitHub only, so `cargo audit` would not see them (technology evaluation, section 2.1) | The daemon's pull request states every crate and licence by hand, and the advisory watch for the transport is a named task of the roadmap |
| 12 | **Boot health's list of required units** | Empty today (`docs/architecture/boot-health-and-rollback.md:831`) | A service could register itself there | The network daemon never does. Boot, install, update and recovery do not depend on it |
| 13 | **P@x's route to a service of the person** | A `request` adapter may only name a socket under `/run/tur/` (`services/tur-pax/src/adapter.rs:207`, `:316-320`). The sandbox for command tools has no home directory and no `/run` (`services/tur-pax/src/sandbox.rs:21-26`) | A per-user daemon keeps its socket in the person's runtime directory and its state in the home directory | **P@x has no route to a per-user network daemon today.** Not settled by ADR-0030; open question 9 of the design gives the options |

## 6. The minimum change that supports the pillar

The brief asks for "the minimum architectural changes required". Measured
against `main` at `4aa89cd`:

| Change | Touches existing components? |
|---|---|
| A new component `services/tur-network/` with its own workspace | No |
| One schema, `schemas/network-trust.schema.json` | A change under `schemas/` makes the `rust` workflow check every component once (`scripts/dev/rust_components.py:16-21`) |
| One hand-started workflow, `exp-network` | No. Experiments are not counted by `gate` (`.github/workflows/gate.yml:14-16`) |
| Error codes under the existing `Network` family | No change to `tur-core` |
| Nothing in `image/` | The image is unchanged until a decision record is accepted |

Later steps do touch the system, and each needs its own decision: a user
unit and a line in `image/programs.tsv` (with the directory in
`Containerfile.containerignore` and a `COPY`, as `image/README.md:141-146`
describes), a page in the Settings registry, tools in a manifest for P@x,
and, for a system-wide node, the first service user, firewall zone and
polkit action of the project.

## 7. Rules the new component has to keep

From the files named; each was read.

- A standalone program that talks to others "over D-Bus, a socket or the
  command line" (`AGENTS.md:60-62`).
- An ADR for anything that "affects an interface, boot, storage, security
  or update behaviour" (`AGENTS.md:106-107`); an interface is frozen before
  parallel work depends on it (`AGENTS.md:108`).
- "Never collect or upload diagnostics silently" and never commit or log
  secrets, keys or personal data (`AGENTS.md:43`, `:46`).
- Every new dependency is recorded with "the version or commit, the licence
  and the reason" (`CONTRIBUTING.md:36-37`).
- "Do not describe something as working unless it was built and tested"
  (`CONTRIBUTING.md:42-43`).
- The rule "Nothing in boot, install, update or recovery may depend on it"
  is written for the AI layer (`AGENTS.md:92-93`). ADR-0030 proposes the
  same rule for the network layer.

Easy to break by accident:

1. Using "device" for a node, or the `tur.devices` address.
2. Adding an asynchronous runtime or a QUIC crate to `tur-pax`, which
   changes the lockfile of every component that tests against it.
3. Choosing a crate under MPL-2.0 or the LGPL. The check is in the
   hand-started `image` workflow, so the failure comes late.
4. Listening on every interface, or listening at all by default. ADR-0021
   set the precedent: loopback only "unless the person turns that on
   explicitly" (`docs/adr/0021-local-ai.md:55-57`).
5. Silent traffic to a relay, a bootstrap node or a public directory.
6. Putting a hostname, a MAC address or the machine identifier into
   anything another node can see.
7. Giving P@x a class 0 tool that sends data off the computer. A
   third-party tool "can never be class 0 for anything that leaves the
   machine" (`docs/adr/0008-assistant-tool-protocol.md:40-42`); the
   project's own tools should not either.
8. Presenting a result from simulated networks on one CI runner as a result
   from real networks or independent machines.

## 8. Inconsistencies noticed, and what was not checked

- `docs/releases/known-issues.md:70-71` says local AI "is not in the
  system"; `image/programs.tsv:26` installs `tur-ai-local`.
- ADR-0027 exists as a file and is missing from the index in
  `docs/adr/README.md`. There is no ADR-0022.
- ADR numbers 0028 and 0029 are in use on unmerged branches
  (`feat/pax-policy-store`, `feat/beside-windows`). No branch that this
  checkout knows of has an ADR-0030. Branches on the server that were never
  fetched here could not be checked.
- An earlier input to this work said that `wasmtime`'s licence string is
  not on the allow-list. The check accepts it: section 5, row 6.

Not checked: the state of firewalld and Avahi in a built image; anything on
the hosting service itself (pull requests, issues, run pages); the report
receiver beyond its deployment unit.
