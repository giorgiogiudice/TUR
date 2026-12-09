<!-- SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0 -->
# Draft entry for the breakthroughs page (not yet proposed)

A draft for `docs/breakthroughs.md`: a dated entry of its own, like the
re-hosting entry, in the page's style. It claims only what
[exp-layers-1](exp-layers-1.md) measured and what its prior-art search
(section 12) does not contradict. The owner decides whether it goes on the
page. Its link is written as it would be on that page
(`reports/exp-layers-1.md`), so it does not resolve from here.

---

### Windows applications in 320 bytes each (9 December 2026)

Today every Windows application on TUR gets its own Wine setup (a
"prefix"): about 1.6 GB and 12 to 15 seconds to create, and every Wine
update has to update every one of them. TUR tested a different shape: one
shared, read-only base per Wine version, and for each application only a
thin layer holding what that application changed. The application's own
sandbox joins the two when it starts, with no privilege and no helper
program, and nothing else about the sandbox changes.

The test ([report](reports/exp-layers-1.md)), on Fedora 45's kernel in a
virtual machine with **SELinux enforcing**: a new application's layer took
**1 to 3 ms and 320 bytes**; Wine started in it as fast as in a full
prefix (0.42 to 0.45 s). **7-Zip and Notepad++ installed, ran, passed their
checks and uninstalled** on layers on ext4, on btrfs and on ext4 with a
case-insensitive drive C:. From inside, seventeen attempts to reach or
change the shared base or another application's layer went as designed:
fourteen refused, and the three changes made through the application's own
view landed in its own layer; the base stayed byte for byte the same.
SELinux logged no denial apart from two made on purpose. Earlier, on the build machines' kernel, all
eight test installers worked on layers, and five applications moved from
one Wine version to the next by rebuilding only their layer's registry on
the new base, and passed again.

**Not new, and what is.** Sharing one base prefix under thin layers has
been done before: a 2020 Wine proposal, NixOS projects such as
nix-overlayfs (which also published a similar three-way registry merge in
November 2026), CrossOver's shared bottles. We found no earlier work that
does it inside the application's own sandbox without FUSE, with a
case-insensitive drive C:, or with published measurements.

**Limits.** Two applications on the kernel TUR ships, eight on another;
one Wine version change, on the build machines' kernel only; a virtual
machine with Fedora's kernel 7.3.8, not TUR's image or its 7.3.3; one run
with SELinux, applications in the desktop user's unconfined domain (TUR
has no policy of its own); only the sandbox for applications allowed on
the network. Once, a layer's previous sandbox had not quite let go when the
next one started: one sandbox per layer is not yet solved. Not in
`tur-runtime` yet.

**Next.** On the image's kernel: the version-change rebase and application
groups, the sandbox without network, and a reliable "previous sandbox is
gone" signal; then layers in `tur-runtime`, behind a flag.
