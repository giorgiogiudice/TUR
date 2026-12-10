#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# Installs exactly the Wine the KMDF overlay is built from: the version in
# wine-rpms.tsv, which must be build-wine.sh's WINE_TAG (checked here, so the
# two cannot drift apart). Fedora replaces Wine in its updates repository
# every few weeks, and an overlay built from one Wine does not run in another
# (run 48669737812).
#
#   install-wine.sh fetch DIR      on the runner, before the container: the
#                                  lock file's RPMs into DIR (the workflow
#                                  keeps DIR in the Actions cache), each
#                                  checked against its SHA-256. Without
#                                  hashes in the lock file it prints the
#                                  downloaded files' SHA-256 and fails.
#   install-wine.sh install DIR    in the Fedora container: installs them
#                                  (or, for "source repo", dnf installs that
#                                  version by name) and nothing else.
#
# Afterwards wine_guard.py compares what is installed with WINE_TAG.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
lock="${here}/wine-rpms.tsv"
die() { echo "install-wine: $*" >&2; exit 1; }

tag="$(sed -n 's/^WINE_TAG=//p' "${here}/build-wine.sh")"
field() { awk -v k="$1" '$1 == k { print $2; exit }' "${lock}"; }
version="$(field version)"
source="$(field source)"
base="$(field base-url)"
[ -n "${tag}" ] || die "no WINE_TAG in build-wine.sh"
[ "wine-${version%%-*}" = "${tag}" ] ||
    die "wine-rpms.tsv pins Wine ${version}, but build-wine.sh builds the overlay from ${tag}"
mapfile -t entries < <(awk '$1 == "rpm" { print $2 " " $3 }' "${lock}")
[ "${#entries[@]}" -gt 0 ] || [ "${source}" = repo ] || die "wine-rpms.tsv lists no RPMs"

cmd="${1:-}"
dir="${2:-}"
[ -n "${dir}" ] || die "usage: install-wine.sh fetch|install DIR"

case "${cmd}" in
fetch)
    if [ "${source}" = repo ]; then
        echo "install-wine: Wine ${version} comes from Fedora's repositories; nothing to fetch"
        exit 0
    fi
    [ "${base}" != - ] && [ -n "${base}" ] ||
        die "wine-rpms.tsv has no base-url yet: fill it in from Koji's build page of wine-${version}"
    mkdir -p "${dir}"
    missing=0
    lines=()
    for entry in "${entries[@]}"; do
        sum="${entry%% *}"
        path="${entry#* }"
        file="${dir}/${path##*/}"
        if [ -f "${file}" ] && [ "${sum}" != - ] && [ "$(sha256sum "${file}" | cut -d' ' -f1)" = "${sum}" ]; then
            lines+=("rpm ${sum} ${path}")
            continue
        fi
        curl -fsSL --retry 3 --max-time 300 -o "${file}.part" "${base%/}/${path}" || die "download failed: ${path}"
        mv "${file}.part" "${file}"
        got="$(sha256sum "${file}" | cut -d' ' -f1)"
        if [ "${sum}" = - ]; then
            missing=1
        elif [ "${got}" != "${sum}" ]; then
            rm -f "${file}"
            die "SHA-256 mismatch for ${path##*/}: the lock file says ${sum}, the download is ${got}"
        fi
        lines+=("rpm ${got} ${path}")
    done
    if [ "${missing}" = 1 ]; then
        echo "install-wine: wine-rpms.tsv has no SHA-256 for some RPMs. The downloads' hashes follow;"
        echo "check them, put them in tests/windows-drivers/kmdf/wine-rpms.tsv, and run again:"
        printf '%s\n' "${lines[@]}"
        for entry in "${entries[@]}"; do rm -f "${dir}/${entry##*/}"; done  # never cache unchecked files
        exit 1
    fi
    echo "install-wine: ${#entries[@]} RPMs of Wine ${version} in ${dir} ($(du -sm "${dir}" | cut -f1) MB), all checked"
    ;;
install)
    if [ "${source}" = repo ]; then
        dnf -y --setopt=install_weak_deps=False install "wine-${version}"
        exit 0
    fi
    files=()
    for entry in "${entries[@]}"; do
        sum="${entry%% *}"
        path="${entry#* }"
        file="${dir}/${path##*/}"
        [ -f "${file}" ] || die "missing ${file}: run install-wine.sh fetch first"
        [ "${sum}" != - ] || die "wine-rpms.tsv has no SHA-256 for ${path##*/}"
        [ "$(sha256sum "${file}" | cut -d' ' -f1)" = "${sum}" ] || die "SHA-256 mismatch: ${file}"
        files+=("${file}")
    done
    dnf -y --setopt=install_weak_deps=False install "${files[@]}"
    ;;
*)
    die "usage: install-wine.sh fetch|install DIR"
    ;;
esac
