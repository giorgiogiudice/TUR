#!/bin/bash
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# The first process of the layers experiment's virtual machine (see vm.sh):
# mounts what a system needs, prepares SELinux when vm.sh asked for it, runs
# vm-inner.sh, powers the machine off. The root file system is a copy of a
# Fedora 45 container; there is no systemd and no network. Runs in CI only.
#
# SELinux (/work/vm-options says SELINUX_REQUESTED=enforcing; the kernel was
# booted with selinux=1 enforcing=0): the targeted policy is loaded here and
# the root file system relabelled from the policy's file contexts, both
# while permissive; then vm-inner.sh is started in the context of a Fedora
# desktop user's session, unconfined_u:unconfined_r:unconfined_t, and turns
# enforcing on itself. This process cannot do that part: it stays in the
# kernel's own domain, kernel_t, which the targeted policy does not allow to
# start a program in another context (no setexec, policy/modules/kernel/
# kernel.te), so the change of context has to be made while permissive.
# What happened is in /work/evidence/selinux-setup.txt, and what vm-inner.sh
# needs to know in selinux-setup.env.
#
# Everything is in one function, read whole before it runs: this process
# keeps reading its script after vm-inner.sh has turned enforcing on, and
# kernel_t may not be allowed to read it then.
export PATH=/usr/sbin:/usr/bin

main() {
mount -t devtmpfs dev /dev 2>/dev/null
exec </dev/console >/dev/console 2>&1
mount -t proc proc /proc
mount -t sysfs sys /sys
mkdir -p /dev/pts /dev/shm
mount -t devpts devpts /dev/pts
mount -t tmpfs -o mode=1777 tmpfs /dev/shm
mount -t tmpfs tmpfs /run
mount -t tmpfs -o mode=1777 tmpfs /tmp
mount -t cgroup2 cgroup2 /sys/fs/cgroup 2>/dev/null
for name in fd stdin stdout stderr; do
    [ -e "/dev/${name}" ] && continue
    case "${name}" in
    fd) ln -s /proc/self/fd /dev/fd ;;
    stdin) ln -s /proc/self/fd/0 /dev/stdin ;;
    stdout) ln -s /proc/self/fd/1 /dev/stdout ;;
    stderr) ln -s /proc/self/fd/2 /dev/stderr ;;
    esac
done
hostname tur-layers-vm
ip link set lo up
echo 1 >/proc/sys/kernel/sysrq
# With no auditd, SELinux's denials reach the kernel log through printk,
# which drops what comes faster than ten lines in five seconds unless this
# is 0 (kernel/audit.c, kauditd_printk_skb).
echo 0 >/proc/sys/kernel/printk_ratelimit
# The harness, as the user, reads the log after each sandbox to tell which
# one made overlayfs warn (layerlib.Store.in_use_warnings). Nothing that is
# measured reads it.
echo 0 >/proc/sys/kernel/dmesg_restrict

echo "tur-vm: kernel $(uname -r), $(nproc) processors, $(grep MemTotal /proc/meminfo | tr -s ' ')"
for module in overlay loop btrfs ntsync; do
    modprobe "${module}" 2>&1 | sed "s/^/tur-vm: modprobe ${module}: /"
done

mkdir -p /work/evidence
SELINUX_REQUESTED=disabled
SELINUX_NOTE=""
if [ -r /work/vm-options ]; then
    . /work/vm-options
fi
policy=not-loaded
context=""
why="${SELINUX_NOTE}"
setup=/work/evidence/selinux-setup.txt
since() {
    awk -v start="$1" -v now="$(date +%s.%N)" 'BEGIN { printf "%.1f", now - start }'
}
if [ "${SELINUX_REQUESTED}" = enforcing ]; then
    {
        echo "asked: enforcing"
        echo "kernel command line: $(cat /proc/cmdline)"
        mount -t securityfs securityfs /sys/kernel/security 2>/dev/null
        echo "security modules: $(cat /sys/kernel/security/lsm 2>&1)"
        echo "configuration: $(grep -E '^SELINUX(TYPE)?=' /etc/selinux/config 2>&1 | tr '\n' ' ')"
        echo "printk_ratelimit: $(cat /proc/sys/kernel/printk_ratelimit)"
        started="$(date +%s.%N)"
        if out="$(load_policy -i 2>&1)"; then
            policy=loaded
        else
            why="load_policy -i failed: $(echo "${out}" | tail -n 3 | tr '\n' ' ')"
        fi
        echo "load_policy -i: ${policy} in $(since "${started}") s ${out}"
        echo "getenforce after the load: $(getenforce 2>&1)"
        echo "this process: $(tr -d '\0' </proc/self/attr/current 2>&1)"
        if [ "${policy}" = loaded ]; then
            # The copy of the container carries no labels. Relabelled while
            # permissive, the root file system only (-x): /proc, /sys and
            # the tmpfs mounts are not on it; /dev, /run and /tmp next.
            # The experiment's file systems do not exist yet: vm-inner.sh
            # labels them when it has made them.
            started="$(date +%s.%N)"
            timeout 10m restorecon -RFx -T 0 / >/work/evidence/restorecon.txt 2>&1
            status=$?
            if [ "${status}" -ne 0 ] && grep -q "invalid option" /work/evidence/restorecon.txt; then
                timeout 10m restorecon -RFx / >>/work/evidence/restorecon.txt 2>&1
                status=$?
            fi
            echo "restorecon of the root file system: exit ${status} in $(since "${started}") s," \
                "$(wc -l </work/evidence/restorecon.txt) lines of output (restorecon.txt)"
            restorecon -RF /dev /run /tmp >>/work/evidence/restorecon.txt 2>&1
            echo "restorecon of /dev, /run, /tmp: exit $?"
            echo "labels:"
            ls -Zd / /vm-init.sh /usr/bin/bash /usr/bin/bwrap /usr/bin/wine /home/tur /work /work/evidence /src \
                /dev/console /dev/kmsg /dev/ntsync /tmp 2>&1 | sed 's/^/  /'
            wanted=unconfined_u:unconfined_r:unconfined_t:s0-s0:c0.c1023
            if out="$(runcon "${wanted}" sh -c 'tr -d "\0" </proc/self/attr/current' 2>&1)" \
                && [ "${out}" = "${wanted}" ]; then
                context="${wanted}"
                echo "runcon into ${wanted}: works"
            else
                why="runcon into ${wanted} failed: ${out}"
                echo "${why}"
            fi
        fi
    } >>"${setup}" 2>&1
    sed 's/^/tur-vm: selinux: /' "${setup}"
fi
printf 'SELINUX_REQUESTED=%q\nSELINUX_POLICY=%q\nSELINUX_CONTEXT=%q\nSELINUX_WHY=%q\n' \
    "${SELINUX_REQUESTED}" "${policy}" "${context}" "${why}" >/work/evidence/selinux-setup.env

# vm-inner.sh ends at most 27 minutes after boot (whatever the relabelling
# took), so that the machine powers off by itself and its disk is clean
# before vm.sh stops QEMU at 30 (the whole run took 8 minutes without
# SELinux, run 48337217039). Its output goes to a file, not a pipe: a
# program left running (a sandbox has its own session) must not keep
# anything waiting. tail stops when vm-inner.sh has ended; the wait is for
# that one process only.
uptime_seconds="$(cut -d. -f1 /proc/uptime)"
limit=$((27 * 60 - uptime_seconds))
if [ "${limit}" -lt 600 ]; then limit=600; fi
session=': >/work/evidence/vm-inner.txt
timeout -k 30s '"${limit}"'s bash /src/tests/experiments/layers/vm-inner.sh >>/work/evidence/vm-inner.txt 2>&1 &
inner=$!
tail -n +1 -f --pid="${inner}" /work/evidence/vm-inner.txt
wait "${inner}"
status=$?
if [ ! -s /work/evidence/kmsg.txt ]; then
    echo "tur-vm: vm-inner.sh ended (status ${status}) before it saved the kernel log; saving it now"
    python3 -I /src/tests/experiments/layers/kmsg.py dump /work/evidence/kmsg.txt
fi
if [ "$(cat /sys/fs/selinux/enforce 2>/dev/null)" = 1 ]; then
    setenforce 0 && echo "tur-vm: SELinux back to permissive for the shutdown"
fi
sync
exit "${status}"'
echo "tur-vm: vm-inner.sh may take ${limit} s"
if [ -n "${context}" ]; then
    echo "tur-vm: measuring as ${context}"
    runcon "${context}" bash -c "${session}"
else
    bash -c "${session}"
fi
echo "tur-vm: finished (status $?)"
sync
# The session (unconfined_t) has put SELinux back to permissive; if that
# failed, kernel_t may be refused the remount, the sysrq and programs, and
# this process ends, which makes the kernel panic and QEMU stop (panic=-1,
# -no-reboot): the disk was synced by the session.
mount -o remount,ro / 2>/dev/null
echo o >/proc/sysrq-trigger 2>/dev/null
sleep 5
busybox poweroff -f
sleep 60
}

main
exit
