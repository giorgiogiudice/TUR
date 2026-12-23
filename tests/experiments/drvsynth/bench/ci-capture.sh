#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# The run half of the driver-synthesis test bench, in a throw-away Fedora 45
# container with Fedora 45's own Wine (workflow exp-drvsynth, job
# "capture"):
#
#   docker run --privileged --network host -e SESSIONS_SCRIPT -e SEALED -v /dev:/dev -v /sys:/sys \
#       -v WINE_RPMS:/wine-rpms:ro \
#       -v /run/udev:/run/udev:ro -v CHECKOUT:/src:ro -v BUILD:/build:ro \
#       -v RUN_DIR:/run/drvsynth -v WORK:/work fedora:45@sha256:... \
#       bash /src/tests/experiments/drvsynth/bench/ci-capture.sh
#
# after the emulated device has been plugged in on the runner and usbmon
# loaded. SESSIONS_SCRIPT is the device's session script (from its manifest,
# relative to its sealed directory, which the workflow has put at
# tests/experiments/drvsynth/sealed/); SEALED=true writes a neutral bundle
# (sessions.py --neutral). Writes /work/handoff (captures and
# timelines) and /work/evidence.
#
# Time limits (the step allows 1200 s): packages 240 + Wine 120 + its check
# 30 + sessions.py 660 (its own deadline is 480 s, plus at most 150 s of
# cleaning up; TERM makes it write its results), each with 10 to 30 s between
# TERM and KILL: 1110 s at most.
# Measured in run 51208232366: 58 s up to the start of sessions.py.
set -euo pipefail

work=/work
mkdir -p "${work}/evidence" "${work}/handoff"
timeout -k 10 240 dnf -y --setopt=install_weak_deps=False install \
    acl util-linux python3 findutils procps-ng libusb1 wireshark-cli \
    >"${work}/evidence/dnf.log" 2>&1 || { tail -n 50 "${work}/evidence/dnf.log"; exit 1; }
# Exactly the Wine the overlay is built from (RPMs fetched on the runner into
# /wine-rpms), and a check of it before anything runs.
timeout -k 10 120 bash /src/tests/windows-drivers/kmdf/install-wine.sh install /wine-rpms \
    >>"${work}/evidence/dnf.log" 2>&1 || { tail -n 50 "${work}/evidence/dnf.log"; exit 1; }
timeout -k 10 30 python3 -I /src/tests/windows-drivers/kmdf/wine_guard.py
id tur >/dev/null 2>&1 || useradd -m -u 1001 tur
{
    . /etc/os-release
    echo "container: ${PRETTY_NAME}"
    echo "kernel (the runner's): $(uname -r)"
    echo "wine: $(wine --version 2>&1)"
    rpm -q wine wine-core libusb1 wireshark-cli | sed 's/^/  /'
    echo "binaries:"
    ls -l /build | sed 's/^/  /'
    echo "device: $(cat /run/drvsynth/ready)"
} | tee "${work}/evidence/versions.txt"

mkdir -p "${work}/build"
cp /build/* "${work}/build/"
chmod -R a+rX "${work}/build"
neutral=()
if [ "${SEALED:-false}" = true ]; then neutral=(--neutral); fi
timeout -k 30 660 python3 -I /src/tests/experiments/drvsynth/bench/sessions.py --build "${work}/build" \
    --evidence "${work}/evidence" --out "${work}/handoff" --run-dir /run/drvsynth --user tur \
    --device-sessions "/src/tests/experiments/drvsynth/sealed/${SESSIONS_SCRIPT:?}" "${neutral[@]}"
