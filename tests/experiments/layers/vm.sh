#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# The part of the layers experiment that has to run on the kernel TUR ships:
# Fedora 45's kernel, booted in a virtual machine (QEMU with KVM) whose root
# file system is a copy of this Fedora 45 container, Wine included. Called by
# container.sh (stage vm), as root, in CI only.
#
# Why a virtual machine: the hosted runner's kernel is Ubuntu's. Whether
# overlayfs accepts case-folded layers, and how it behaves without privilege,
# depends on the kernel version, and the kill criterion of the experiment
# names the image's kernel.
#
# How: Fedora's kernel packages are unpacked without their install scripts
# (no boot loader, no dracut); a small initramfs made here loads the modules
# for a virtio disk and ext4 and hands over to vm-init.sh on the root image;
# vm-inner.sh does the measuring and writes into /work/evidence on that
# image, which is copied out when the machine has powered off. The machine
# has no network.
#
# SELinux: TUR_SELINUX=enforcing (the workflow's default) installs Fedora's
# targeted policy into the root image and boots the kernel with selinux=1
# enforcing=0; vm-init.sh loads the policy and relabels, vm-inner.sh turns
# enforcing on (see there). TUR_SELINUX=disabled boots with selinux=0, as the
# runs before December 2026 did.
set -euo pipefail

src=/src/tests/experiments/layers
work=/work
evidence="${work}/evidence/vm"
vm="${work}/vm"
mkdir -p "${evidence}" "${vm}"

not_run() {
    echo "NOT RUN: $*" | tee "${evidence}/not-run.txt"
    exit 0
}

dnf -y --setopt=install_weak_deps=False install qemu-system-x86-core busybox xz zstd gzip cpio iproute \
    >"${evidence}/dnf-vm.log" 2>&1 || { tail -n 40 "${evidence}/dnf-vm.log"; not_run "QEMU could not be installed"; }

[ -c /dev/kvm ] && [ -w /dev/kvm ] || not_run "this runner has no usable /dev/kvm"

echo "== Fedora's kernel, unpacked"
mkdir -p "${vm}/rpms"
(cd "${vm}/rpms" && dnf -y download kernel-core kernel-modules-core kernel-modules >>"${evidence}/dnf-vm.log" 2>&1) \
    || { tail -n 40 "${evidence}/dnf-vm.log"; not_run "the kernel packages could not be downloaded"; }
ls -l "${vm}/rpms" | tee "${evidence}/kernel-packages.txt"
rpm -ivh --nodeps --noscripts "${vm}"/rpms/*.rpm >>"${evidence}/dnf-vm.log" 2>&1 \
    || { tail -n 40 "${evidence}/dnf-vm.log"; not_run "the kernel packages could not be unpacked"; }
kver="$(ls /lib/modules | sort -V | tail -n 1)"
depmod -a "${kver}"
kernel="/lib/modules/${kver}/vmlinuz"
[ -f "${kernel}" ] || not_run "no kernel image at ${kernel}"

selinux="${TUR_SELINUX:-enforcing}"
selinux_note=""
case "${selinux}" in
enforcing)
    # load_policy, restorecon, setfiles, sestatus (policycoreutils);
    # getenforce, setenforce, matchpathcon, getsebool (libselinux-utils);
    # runcon and chcon are coreutils', setfattr is attr's: both are there.
    # Installed after the kernel packages were unpacked: no rpm transaction
    # in this container runs with a policy present.
    status=0
    dnf -y --setopt=install_weak_deps=False install selinux-policy-targeted policycoreutils libselinux-utils \
        >>"${evidence}/dnf-vm.log" 2>&1 || status=$?
    if [ -x /usr/bin/load_policy ] && [ -x /usr/bin/setenforce ] && [ -x /usr/bin/restorecon ] \
        && ls /etc/selinux/targeted/policy/policy.* >/dev/null 2>&1; then
        printf 'SELINUX=enforcing\nSELINUXTYPE=targeted\n' >/etc/selinux/config
    else
        tail -n 40 "${evidence}/dnf-vm.log" || true
        selinux_note="the SELinux packages could not be installed (dnf exit ${status})"
        selinux=not-installed
    fi
    ;;
disabled) ;;
*) not_run "TUR_SELINUX must be enforcing or disabled, not '${selinux}'" ;;
esac
echo "SELinux asked for: ${TUR_SELINUX:-enforcing (default)}; prepared: ${selinux} ${selinux_note}" \
    | tee "${evidence}/selinux-asked.txt"
# The kernel is whatever Fedora 45 ships that day: its exact version is
# recorded here, in kernel.txt and by the machine itself (vm-environment.txt).
echo "${kver}" >"${evidence}/kernel.txt"
{
    echo "kernel in the virtual machine: ${kver}"
    rpm -q kernel-core kernel-modules-core kernel-modules qemu-system-x86-core busybox selinux-policy-targeted \
        policycoreutils libselinux-utils 2>&1 | sed 's/^/  /' || true
    grep -E '^CONFIG_(OVERLAY_FS|UNICODE|EXT4_FS|BTRFS_FS|USER_NS|NTSYNC|TMPFS_XATTR|SECURITY_SELINUX|AUDIT|LSM)' \
        "/lib/modules/${kver}/config" 2>/dev/null | sed 's/^/  /' || echo "  (no kernel configuration found)"
} | tee "${evidence}/vm-versions.txt"

echo "== initramfs"
init="${vm}/initramfs"
rm -rf "${init}"
mkdir -p "${init}/bin" "${init}/dev" "${init}/proc" "${init}/sys" "${init}/newroot" "${init}/mods"
cp "$(command -v busybox)" "${init}/bin/busybox"
mknod "${init}/dev/console" c 5 1
number=0
# A module built into the kernel prints "builtin" and is skipped; one that
# is not found at all shows on the console when the root cannot be mounted.
for module in virtio_pci virtio_blk ext4; do
    modprobe -S "${kver}" --show-depends "${module}" 2>/dev/null | awk '$1 == "insmod" { print $2 }' || true
done | awk '!seen[$0]++' >"${vm}/modules.txt"
while read -r file; do
    number=$((number + 1))
    name="$(basename "${file}")"
    out="$(printf '%s/mods/%03d-%s.ko' "${init}" "${number}" "${name%%.ko*}")"
    case "${file}" in
    *.xz) xz -dc "${file}" >"${out}" ;;
    *.zst) zstd -dc "${file}" >"${out}" ;;
    *.gz) gzip -dc "${file}" >"${out}" ;;
    *) cp "${file}" "${out}" ;;
    esac
done <"${vm}/modules.txt"
echo "modules in the initramfs: $(ls "${init}/mods" | tr '\n' ' ')" | tee -a "${evidence}/vm-versions.txt"
cat >"${init}/init" <<'INIT'
#!/bin/busybox sh
/bin/busybox mount -t devtmpfs dev /dev
exec </dev/console >/dev/console 2>&1
/bin/busybox mount -t proc proc /proc
/bin/busybox mount -t sysfs sys /sys
for module in /mods/*.ko; do
    /bin/busybox insmod "${module}" || echo "initramfs: insmod ${module} failed"
done
tries=0
while [ ! -b /dev/vda ] && [ "${tries}" -lt 30 ]; do
    /bin/busybox sleep 1
    tries=$((tries + 1))
done
if ! /bin/busybox mount -t ext4 /dev/vda /newroot; then
    echo "initramfs: the root file system could not be mounted"
    /bin/busybox ls -l /dev
    /bin/busybox poweroff -f
fi
exec /bin/busybox switch_root /newroot /vm-init.sh
INIT
chmod 0755 "${init}/init"
(cd "${init}" && find . | cpio -o -H newc 2>/dev/null | gzip -1 >"${vm}/initramfs.img")

echo "== root image: a copy of this container"
truncate -s 48G "${vm}/root.img"
mkfs.ext4 -q -F -L tur-vm-root "${vm}/root.img"
mkdir -p /mnt/vmroot
mount -o loop "${vm}/root.img" /mnt/vmroot
cp -ax / /mnt/vmroot/
mkdir -p /mnt/vmroot/proc /mnt/vmroot/sys /mnt/vmroot/dev /mnt/vmroot/run /mnt/vmroot/tmp \
    /mnt/vmroot/src /mnt/vmroot/work/evidence /mnt/vmroot/work/downloads
cp -a /src/tests /mnt/vmroot/src/
cp -a "${work}/downloads/." /mnt/vmroot/work/downloads/ 2>/dev/null || true
chown -R 1001:1001 /mnt/vmroot/work
# What vm-init.sh is to prepare (sourced there).
printf 'SELINUX_REQUESTED=%q\nSELINUX_NOTE=%q\n' "${selinux}" "${selinux_note}" >/mnt/vmroot/work/vm-options
install -m 0755 "${src}/vm-init.sh" /mnt/vmroot/vm-init.sh
df -h /mnt/vmroot | tail -n 1
umount /mnt/vmroot

echo "== virtual machine"
cpus="$(nproc)"
# Leave the runner 4 GiB of its memory (16 GiB on a standard hosted runner:
# the machine gets 10 GiB), never more than 10 GiB, never less than 2.
memory=$(($(awk '/^MemTotal:/ { print $2 }' /proc/meminfo) / 1024 - 4096))
if [ "${memory}" -gt 10240 ]; then memory=10240; fi
if [ "${memory}" -lt 2048 ]; then memory=2048; fi
echo "virtual machine: ${cpus} processors, ${memory} MiB" | tee -a "${evidence}/vm-versions.txt"
# SELinux's denials have no auditd to go to: the kernel prints them (audit
# left unset, not audit=0, which would drop them), with room for 8192
# waiting records, into a 16 MiB log that nothing has to read in time.
if [ "${selinux}" = enforcing ]; then
    security="selinux=1 enforcing=0 audit_backlog_limit=8192"
else
    security="selinux=0 audit=0"
fi
append="console=ttyS0 panic=-1 ${security} log_buf_len=16M loglevel=4"
echo "kernel command line: ${append}" | tee -a "${evidence}/vm-versions.txt"
status=0
timeout 30m qemu-system-x86_64 -machine q35,accel=kvm -cpu host -smp "${cpus}" -m "${memory}M" \
    -kernel "${kernel}" -initrd "${vm}/initramfs.img" \
    -append "${append}" \
    -drive "file=${vm}/root.img,format=raw,if=virtio,cache=unsafe" \
    -nic none -nographic -no-reboot </dev/null | tee "${evidence}/qemu-console.txt" || status=$?
echo "QEMU ended with status ${status}" | tee -a "${evidence}/vm-versions.txt"

echo "== evidence out of the root image"
if mount -o loop "${vm}/root.img" /mnt/vmroot; then
    cp -a /mnt/vmroot/work/evidence/. "${evidence}/" 2>/dev/null || true
    umount /mnt/vmroot || true
else
    echo "the root image could not be mounted again: no evidence from inside the machine" | tee -a "${evidence}/vm-versions.txt"
fi
rm -f "${vm}/root.img"
ls -la "${evidence}" | head -n 60 || true
