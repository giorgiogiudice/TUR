#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# What the layers experiment measures inside its virtual machine, on Fedora
# 45's kernel with Fedora 45's Wine (see vm.sh and vm-init.sh). As root: the
# file systems and the kernel's messages. As the user "tur": everything else.
#
# SELinux: when vm-init.sh loaded the policy and started this script in a
# desktop user's context (selinux-setup.env), this script turns enforcing
# on before anything is measured, records the state, labels the
# experiment's file systems as a user's ~/.local/share is labelled (where
# tur-runtime keeps prefixes, $XDG_DATA_HOME/tur/runtime), and at the end
# writes the whole kernel log (kmsg.txt), the denials in it (avc.txt) and a
# verdict (selinux.json, selinux.txt): "enforcing (verified)" only when
# enforcing held from start to end and a denial made on purpose at each end
# (kmsg.py probe) was refused and found in the log.
set -uo pipefail

src=/src/tests/experiments/layers
work=/work
evidence="${work}/evidence"

as_tur() {
    setpriv --reuid=1001 --regid=1001 --init-groups \
        env HOME=/home/tur USER=tur LOGNAME=tur PATH=/usr/bin:/usr/sbin LANG=C.UTF-8 "$@"
}

context_now() {
    tr -d '\0' 2>/dev/null </proc/self/attr/current || echo "unreadable"
}

{
    echo "kernel: $(uname -r)"
    echo "wine: $(wine --version 2>&1)"
    echo "bubblewrap: $(bwrap --version 2>&1)"
    echo "overlay module parameters:"
    for file in /sys/module/overlay/parameters/*; do
        echo "  $(basename "${file}") = $(cat "${file}")"
    done
    echo "ext4 casefold support: $(cat /sys/fs/ext4/features/casefold 2>&1)"
    echo "unprivileged user namespaces: user.max_user_namespaces = $(cat /proc/sys/user/max_user_namespaces)"
    echo "ntsync device: $(ls -l /dev/ntsync 2>&1)"
} | tee "${evidence}/vm-environment.txt"

echo "== SELinux"
SELINUX_REQUESTED=disabled
SELINUX_POLICY=not-loaded
SELINUX_CONTEXT=""
SELINUX_WHY=""
if [ -r "${evidence}/selinux-setup.env" ]; then
    . "${evidence}/selinux-setup.env"
fi
enforcing_set=no
if [ "${SELINUX_REQUESTED}" = disabled ]; then
    selinux_state="disabled (as asked: the kernel was booted with selinux=0)"
elif [ "${SELINUX_REQUESTED}" != enforcing ]; then
    selinux_state="NOT enforcing: ${SELINUX_WHY:-vm.sh did not prepare SELinux (${SELINUX_REQUESTED})}"
elif [ "${SELINUX_POLICY}" != loaded ]; then
    selinux_state="NOT enforcing: ${SELINUX_WHY:-the policy was not loaded}"
elif [ -z "${SELINUX_CONTEXT}" ] || [ "$(context_now)" != "${SELINUX_CONTEXT}" ]; then
    selinux_state="NOT enforcing: the measurement would run as $(context_now), not as a desktop user's session (${SELINUX_WHY:-runcon was not used})"
elif ! out="$(setenforce 1 2>&1)"; then
    selinux_state="NOT enforcing: setenforce 1 failed: ${out}"
elif [ "$(getenforce 2>&1)" != Enforcing ] || [ "$(cat /sys/fs/selinux/enforce 2>&1)" != 1 ]; then
    selinux_state="NOT enforcing: after setenforce 1, getenforce says $(getenforce 2>&1)"
else
    enforcing_set=yes
    selinux_state=enforcing
fi
start_mode="$(getenforce 2>/dev/null || echo unavailable)"
{
    echo "state at the start: ${selinux_state}"
    echo "getenforce: ${start_mode}; /sys/fs/selinux/enforce: $(cat /sys/fs/selinux/enforce 2>&1)"
    echo "this script: $(id 2>&1)"
    echo "user tur: $(as_tur id 2>&1)"
    sestatus 2>&1
    echo "booleans: $(getsebool selinuxuser_execheap selinuxuser_execmod selinuxuser_execstack deny_execmem \
        2>&1 | tr '\n' ';')"
    echo "a user's ~/.local/share (where tur-runtime keeps prefixes) would be labelled:" \
        "$(matchpathcon -n /home/tur/.local/share/tur/runtime 2>&1)"
} >"${evidence}/selinux.txt" 2>&1
cat "${evidence}/selinux.txt"
# A denial on purpose, as the user, to show that denials reach the log.
as_tur python3 -I "${src}/kmsg.py" probe >"${evidence}/selinux-probe-start.json" 2>>"${evidence}/selinux.txt"
echo "probe at the start: $(cat "${evidence}/selinux-probe-start.json" 2>&1)" | tee -a "${evidence}/selinux.txt"

echo "== file systems"
bash "${src}/fs-setup.sh" "${work}/fs" 1001:1001 2>&1 | tee "${evidence}/file-systems.txt"
chown 1001:1001 "${work}" "${evidence}"
if [ "${SELINUX_POLICY}" = loaded ]; then
    # Fresh file systems carry no labels (unlabeled_t). The store gets what
    # the policy gives a user's ~/.local/share; new files inherit it.
    data_label="$(matchpathcon -n /home/tur/.local/share/tur/runtime 2>/dev/null)"
    case "${data_label}" in
    *:data_home_t:*) ;;
    *)
        echo "matchpathcon gave '${data_label}'; data_home_t is used instead" | tee -a "${evidence}/selinux.txt"
        data_label=unconfined_u:object_r:data_home_t:s0
        ;;
    esac
    for name in ext4 ext4cf btrfs; do
        chcon -R "${data_label}" "${work}/fs/${name}" 2>&1 | head -n 5
    done
    {
        echo "the experiment's file systems, labelled ${data_label}:"
        ls -Zd "${work}"/fs/ext4 "${work}"/fs/ext4cf "${work}"/fs/btrfs 2>&1 | sed 's/^/  /'
    } | tee -a "${evidence}/selinux.txt"
fi

echo "== file-system matrix on this kernel"
python3 -I "${src}/fsmatrix.py" --fs-root "${work}/fs" --user tur --out "${evidence}/fsmatrix.json" \
    || echo "the matrix failed"

echo "== Wine on layers on this kernel"
mkdir -p /tmp/.X11-unix
chmod 1777 /tmp/.X11-unix
as_tur python3 -I "${src}/experiment.py" --work "${work}" --evidence "${evidence}" \
    --apps /src/tests/windows-runtime/apps.json --phases preflight,h1,mini,safety \
    || echo "the experiment failed"

echo "== SELinux at the end"
{
    echo "labels after the experiment:"
    ls -Zd "${work}"/fs/*/store "${work}"/fs/*/store/bases/fresh/root "${work}"/fs/*/store/bases/fresh/c \
        "${work}"/fs/*/store/bases/fresh/root/system.reg "${work}"/fs/*/store/layers/* /tmp/.X11-unix 2>&1 \
        | sed 's/^/  /'
} >>"${evidence}/selinux.txt" 2>&1
as_tur python3 -I "${src}/kmsg.py" probe >"${evidence}/selinux-probe-end.json" 2>>"${evidence}/selinux.txt"
echo "probe at the end: $(cat "${evidence}/selinux-probe-end.json" 2>&1)" | tee -a "${evidence}/selinux.txt"
end_mode="$(getenforce 2>/dev/null || echo unavailable)"
echo "getenforce at the end: ${end_mode}" | tee -a "${evidence}/selinux.txt"
python3 -I "${src}/kmsg.py" dump "${evidence}/kmsg.txt"
python3 -I "${src}/kmsg.py" analyse --kmsg "${evidence}/kmsg.txt" --avc "${evidence}/avc.txt" \
    --out "${evidence}/selinux.json" --state "${selinux_state}" --start-mode "${start_mode}" \
    --end-mode "${end_mode}" --probe "${evidence}/selinux-probe-start.json" \
    --probe "${evidence}/selinux-probe-end.json" 2>&1 | tee -a "${evidence}/selinux.txt"
head -n 30 "${evidence}/avc.txt" 2>&1
# vm-init.sh's session puts SELinux back to permissive once this has ended.
echo "enforcing set by this script: ${enforcing_set}" >>"${evidence}/selinux.txt"

grep -iE 'overlay|casefold|ext4|btrfs' "${evidence}/kmsg.txt" 2>/dev/null | tail -n 200 >"${evidence}/vm-dmesg.txt"
chmod -R a+rX "${evidence}"
df -h "${work}" "${work}"/fs/* | tee "${evidence}/vm-disk.txt"
