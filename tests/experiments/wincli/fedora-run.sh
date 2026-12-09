#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# The Linux candidates of the wincli experiment, inside a Fedora 45
# container with Fedora 45's own Wine (the Wine TUR would ship). Started by
# .github/workflows/exp-wincli.yml as
#
#   docker run --privileged --network host \
#       -v CHECKOUT:/src:ro -v WORK:/work fedora:45@sha256:... \
#       bash /src/tests/experiments/wincli/fedora-run.sh
#
# WORK/dl holds the two PowerShell 7 archives (MIT, published by Microsoft),
# fetched and checked by the workflow; they are unpacked here, used and
# thrown away with the runner. Nothing is committed or redistributed.
#
# The container is privileged for two things: registering binfmt_misc
# handlers (integration.py), and giving every candidate a process namespace
# of its own (unshare), so that no command of the corpus (taskkill, kill by
# name or by number, Stop-Process, ...) can signal anything outside its own
# candidate. It does not share the runner's process namespace or its
# systemd and D-Bus sockets any more: they were added for the service
# manager, which run 43557334087 still found unreachable ("offline"), and
# with them a command run as root here could have reached the runner. The
# runner's network is shared so that ipconfig and friends see a real one.
#
# Windows environments live under /opt/wincli, which root owns: Wine
# refuses to create one in a directory that belongs to somebody else, and
# WORK belongs to the runner's user.
set -euo pipefail

src=/src/tests/experiments/wincli
work=/work
ev="${work}/evidence"
build="${work}/build"
base=/opt/wincli
mkdir -p "${ev}" "${build}" "${base}/p"
export PYTHONDONTWRITEBYTECODE=1 WINEDEBUG=-all TZ=UTC
# Wine's diagnostics for starting environments and for the bring-ups (into
# log files, see run.py): errors, DLL loads, with time and process; no fixme.
export WINCLI_DIAG_WINEDEBUG="+timestamp,+pid,+loaddll,fixme-all"
# PowerShell reports usage to Microsoft and looks for updates unless told not
# to; TUR never uploads anything silently, and neither does this test.
export POWERSHELL_TELEMETRY_OPTOUT=1 POWERSHELL_UPDATECHECK=Off
only="${WINCLI_ONLY:-}"
export WINCLI_FRESH="${WINCLI_FRESH:-0}"

stamp() { echo "$(date -u +%H:%M:%S) $*" | tee -a "${ev}/timings.txt"; }
mem_pid=""
finish() {
    local rc=$?
    set +e
    # The memory logger first: nothing below may wait for it (run 48304479446
    # sat 70 minutes in a bare `wait` that was waiting for it).
    [ -n "${mem_pid}" ] && kill "${mem_pid}" 2>/dev/null
    stamp "fedora-run.sh ends with ${rc}"
    {
        echo "== free -m"; free -m
        echo "== processes still running"; ps -eo pid,ppid,stat,rss,etime,args --sort=-rss | head -n 40
        echo "== dmesg, last 80 lines"; dmesg 2>&1 | tail -n 80
        echo "== out-of-memory lines in dmesg"; dmesg 2>&1 | grep -i -E 'out of memory|oom-kill|oom_reaper|killed process' || echo none
    } >"${ev}/system-after.txt" 2>&1
    chmod -R a+rX "${ev}" 2>/dev/null
    exit "${rc}"
}
trap finish EXIT

stamp "packages"
installed=0
for attempt in 1 2 3; do
    if dnf -y --setopt=install_weak_deps=False install \
        wine mingw64-gcc mingw64-binutils mingw64-headers mingw64-crt \
        python3 iproute iputils traceroute bind-utils procps-ng findutils util-linux tar unzip curl \
        systemd glibc-langpack-en libicu openssl-libs krb5-libs zlib coreutils \
        >>"${ev}/dnf.log" 2>&1; then
        installed=1
        break
    fi
    echo "dnf attempt ${attempt} failed" | tee -a "${ev}/dnf.log"
    sleep 20
done
[ "${installed}" = 1 ] || { tail -n 60 "${ev}/dnf.log"; exit 1; }
# Memory every ten seconds, for a candidate that dies (run 43557334087).
# It never ends by itself before 75 minutes, so nothing may `wait` for it
# (only for the PIDs it means, below); finish() kills it, and the cap makes
# sure it cannot outlive the script whatever happens. Its output goes to its
# own file, never to the container's standard output, and its standard input
# is /dev/null, so no pipe or command substitution can be held open by it.
( end=$((SECONDS + 4500))
  while [ "${SECONDS}" -lt "${end}" ] && sleep 10; do
    echo "$(date -u +%H:%M:%S) $(free -m | awk '/^Mem:/ {printf "used=%sM avail=%sM ", $3, $7} /^Swap:/ {printf "swap_used=%sM", $3}')"
  done ) </dev/null >"${ev}/memory.log" 2>&1 &
mem_pid=$!
# The judge's language, now that the locale is installed.
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8

echo "== PowerShell 7 (unpacked from the workflow's download)"
mkdir -p "${work}/pwsh-linux" "${work}/pwsh-win"
tar -xzf "${work}"/dl/powershell-*-linux-x64.tar.gz -C "${work}/pwsh-linux"
chmod +x "${work}/pwsh-linux/pwsh"
unzip -q -o "${work}"/dl/PowerShell-*-win-x64.zip -d "${work}/pwsh-win"

{
    . /etc/os-release
    echo "container: ${PRETTY_NAME}"
    echo "kernel (the runner's): $(uname -r)"
    echo "wine: $(wine --version 2>&1)"
    echo "pwsh (Linux): $("${work}/pwsh-linux/pwsh" -NoLogo -NoProfile -Command '$PSVersionTable.PSVersion.ToString()' 2>&1 | tail -n 1)"
    echo "pwsh (Windows) file: $(ls -l "${work}/pwsh-win/pwsh.exe" | awk '{print $5}') bytes"
    echo "python: $(python3 --version)"
    echo "packages:"
    rpm -q wine wine-core mingw64-gcc iproute traceroute bind-utils systemd libicu | sed 's/^/  /' || true
    pe="$(dirname "$(find /usr/lib64 /usr/lib -name cmd.exe -path '*x86_64-windows*' 2>/dev/null | head -n 1)")"
    echo "wine PE directory: ${pe}"
    echo "wine programs shipped (*.exe, *.com):"
    find "${pe}" -maxdepth 1 \( -name '*.exe' -o -name '*.com' \) -printf '%f ' 2>/dev/null | fold -s -w 110 | sed 's/^/  /'
    echo
    echo "service manager reachable: $(systemctl is-system-running 2>&1 | head -n 1)"
    echo "network interfaces: $(ip -o link show | awk -F': ' '{print $2}' | tr '\n' ' ')"
} | tee "${ev}/versions.txt"

echo "== build the launcher, the bridge and the test program"
for name in turrun turshim hello; do
    x86_64-w64-mingw32-gcc -O2 -Wall -o "${build}/${name}.exe" "${src}/win32/${name}.c" 2>&1 | tee -a "${ev}/build.log"
done
ls -l "${build}" | tee -a "${ev}/build.log"

echo "== a Windows environment to copy"
stamp "template: wineboot -u"
template="${base}/prefix-template"
WINEPREFIX="${template}" WINEDEBUG="${WINCLI_DIAG_WINEDEBUG}" WINEDLLOVERRIDES="mscoree=;mshtml=" \
    timeout -k 10 600 wineboot -u </dev/null >"${ev}/wineboot.log" 2>&1 \
    || echo "wineboot -u ended with $?" | tee -a "${ev}/wineboot.log"
stamp "template: wineserver -w"
WINEPREFIX="${template}" timeout -k 10 300 wineserver -w </dev/null >>"${ev}/wineboot.log" 2>&1 \
    || echo "wineserver -w ended with $?" | tee -a "${ev}/wineboot.log"
# Nothing may still be writing to the template while it is copied.
WINEPREFIX="${template}" timeout 60 wineserver -k </dev/null >>"${ev}/wineboot.log" 2>&1 || true
stamp "template: done"
if [ ! -d "${template}/drive_c/windows" ] || [ ! -d "${template}/dosdevices" ]; then
    echo "Wine did not create a Windows environment:"
    tail -n 40 "${ev}/wineboot.log"
    exit 1
fi
mkdir -p "${template}/drive_c/turrun" "${template}/drive_c/turshim"
cp "${build}/turrun.exe" "${template}/drive_c/turrun/"
# TUR's own commands inside the Windows environment: one bridge program
# under each name (see winshell/shims.py for what each does). The list is
# the keys of shims.SHIMS; test_wincli.py checks that they agree. Written
# out, not computed here: a failing command substitution would end this
# script under `set -e`.
shim_names="ipconfig getmac route tracert nslookup tasklist taskkill systeminfo tree tar curl powershell pwsh winget shutdown sfc chkdsk dism format diskpart bcdedit bcdboot bootrec bootsect find findstr sort certutil xcopy robocopy"
for name in ${shim_names}; do
    cp "${build}/turshim.exe" "${template}/drive_c/turshim/${name}.exe"
done
ls "${template}/drive_c" "${template}/dosdevices" | tee -a "${ev}/versions.txt"

# A copy of the template per candidate. No wineserver is started here: the
# candidate starts its environment itself, inside its own process namespace
# (a wineserver must live in the namespace of its clients), with Wine's
# output in a log file (run.py, warm_prefix).
prefix_for() {
    local dir="${base}/p/$1"
    rm -rf "${dir}"
    cp -a "${template}" "${dir}" || return 1
    if [ "$2" = "plain" ]; then rm -rf "${dir}/drive_c/turshim"; fi
}

echo "== Windows command names for a Linux shell (candidate bash-shims)"
# Only names that mean nothing on Linux get one: a name Linux already has
# (ping, tar, find, sort, ...) is left alone, and listed.
mkdir -p "${work}/shimbin"
: >"${ev}/bash-shim-collisions.txt"
for name in dir copy del erase ren rename move md rd type cls ver vol title path assoc ftype set call start \
    pushd popd mklink echo cd if for rem ipconfig ping tracert nslookup tasklist taskkill systeminfo where \
    findstr find sort more fc tree xcopy robocopy attrib sc net reg certutil tar curl schtasks shutdown winget \
    getmac arp netstat route wmic setx icacls fsutil chcp subst powershell hostname whoami sfc chkdsk dism cmd \
    format diskpart bcdedit timeout date time exit mkdir rmdir; do
    if bash -c "type ${name}" >/dev/null 2>&1; then
        echo "${name}: $(bash -c "type ${name}" 2>&1 | head -n 1)" >>"${ev}/bash-shim-collisions.txt"
    else
        printf '#!/bin/sh\nexec python3 -I %s --argv %s "$@"\n' "${src}/winshell/tur-winshell" "${name}" >"${work}/shimbin/${name}"
        chmod +x "${work}/shimbin/${name}"
    fi
done
echo "names given a shim: $(ls "${work}/shimbin" | tr '\n' ' ')" | tee -a "${ev}/versions.txt"
echo "names Linux already has: $(cut -d: -f1 "${ev}/bash-shim-collisions.txt" | tr '\n' ' ')" | tee -a "${ev}/versions.txt"

export WINCLI_WINE=wine WINCLI_PWSH="${work}/pwsh-linux/pwsh" WINCLI_PWSH_WIN='Z:\work\pwsh-win\pwsh.exe'
export WINCLI_SHIMBIN="${work}/shimbin" WINCLI_BUILD="${build}"

# One process namespace per candidate: a command of the corpus sees, and
# can signal, only its own candidate's processes. bash is the namespace's
# first process so that orphans (Wine starts every program through a double
# fork) are reaped; --kill-child takes the whole namespace down when unshare
# ends, whatever ends it.
isolate=()
if unshare --pid --fork --mount-proc --kill-child true >/dev/null 2>&1; then
    isolate=(unshare --pid --fork --mount-proc --kill-child bash -c '"$@"; exit $?' candidate)
    echo "candidates: each in its own process namespace (unshare --pid --mount-proc)" | tee -a "${ev}/versions.txt"
else
    echo "candidates: unshare failed; they share the container's process namespace" | tee -a "${ev}/versions.txt"
fi

# candidate NAME plain|shims BUDGET-SECONDS. The budget is run.py's (commands
# not started by then are recorded as not run; it counts from the start, so
# it includes the bring-up); timeout(1) is the backstop: the budget plus the
# longest timeout of one command in corpus.py (300 s, winget install) plus
# 60 s to kill it and save. run.py saves after every command, so the
# backstop loses at most the command it interrupts.
candidate() {
    local name="$1" kind="$2" budget="$3"
    local prefix="${base}/p/${name}"
    stamp "candidate ${name}: copy the environment"
    if ! prefix_for "${name}" "${kind}"; then
        echo "candidate ${name}: could not copy the Windows environment" | tee -a "${ev}/${name}.log"
        return 0
    fi
    stamp "candidate ${name}: start (budget ${budget} s)"
    WINCLI_PREFIX="${prefix}" timeout -k 30 $((budget + 360)) "${isolate[@]}" \
        python3 -I "${src}/run.py" --candidate "${name}" --out "${ev}" --budget "${budget}" ${only:+--only "${only}"} \
        >"${ev}/${name}.log" 2>&1 || echo "candidate ${name} ended with $?" | tee -a "${ev}/${name}.log"
    WINEPREFIX="${prefix}" timeout 60 wineserver -k </dev/null >/dev/null 2>&1 || true
    rm -rf "${prefix}" || true  # 1.8 GB each; nothing reads it afterwards
    stamp "candidate ${name}: end"
    tail -n 3 "${ev}/${name}.log" || true
}

echo "== candidates"
# Two streams. Plain Wine's two candidates one after the other (what hung in
# run 43557334087 was each environment's first Wine command, not running
# side by side, but they are the heaviest and nothing is lost by waiting);
# the others, in their own environments, beside them.
#
# Budgets, from run 48304479446 (seconds the candidate took there): wine-cmd
# 300 (28); wine-pwsh 600 (5, it did not start; if it does, 179 PowerShell
# starts under Wine are unmeasured, and what does not fit is recorded as not
# run); pwsh-native 240 (54); pwsh-compat 300 (76); router 480 (120, with
# the bridge's 31 commands answered at once by its 253; now they do their
# work, about 110 s in bash-shims for all its 237, and a bridge that never
# starts costs 30 s per command before turshim gives up); bash-shims 300
# (111). Stream B: 1320 s of budgets for about 360 s measured.
#
# Wait for exactly these two: a bare `wait` also waits for the memory
# logger, which does not end (run 48304479446 lost integration and 70
# runner-minutes to that).
( candidate wine-cmd plain 300; candidate wine-pwsh plain 600 ) &
stream_a=$!
( candidate pwsh-native plain 240; candidate pwsh-compat shims 300; candidate router shims 480
  candidate bash-shims shims 300 ) &
stream_b=$!
wait "${stream_a}" || true
wait "${stream_b}" || true

echo "== integration and safety"
stamp "integration: copy the environment"
prefix="${base}/p/integration"
if prefix_for integration shims; then
    stamp "integration: start"
    WINCLI_PREFIX="${prefix}" WINCLI_EVIDENCE="${ev}" timeout -k 30 900 python3 -I "${src}/integration.py" --out "${ev}" \
        >"${ev}/integration.log" 2>&1 || echo "integration ended with $?" | tee -a "${ev}/integration.log"
    WINEPREFIX="${prefix}" timeout 60 wineserver -k </dev/null >/dev/null 2>&1 || true
    stamp "integration: end"
    tail -n 5 "${ev}/integration.log" || true
else
    echo "integration: could not copy the Windows environment" | tee -a "${ev}/integration.log"
fi

# What a Windows environment costs on disk, for the report.
{
    echo "prefix template: $(du -sh "${template}" | cut -f1)"
    echo "PowerShell for Linux, unpacked: $(du -sh "${work}/pwsh-linux" | cut -f1)"
    echo "PowerShell for Windows, unpacked: $(du -sh "${work}/pwsh-win" | cut -f1)"
} | tee -a "${ev}/versions.txt" || true
