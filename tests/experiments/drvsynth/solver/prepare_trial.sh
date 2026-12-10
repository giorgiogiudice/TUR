#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# A fresh trial directory for one solver session (run by the lead, on the
# host where the session runs; nothing here talks to the network).
#
#   prepare_trial.sh BASE_DIR BUNDLE_DIR [NAME] [--allow-lint-hits]
#
# Makes BASE_DIR/NAME (default trial-<UTC time>) holding
#   bundle/              a copy of BUNDLE_DIR (a device's hand-off bundle), read-only
#   INSTRUCTIONS.md      solver/INSTRUCTIONS.md, read-only
#   submission/NOTES.md  solver/NOTES.template.md
#   work/                the solver's scratch space
# The copies lose their licence line (it names the project). The whole
# directory is checked with bench/handoff_lint.py (built-in rules: no
# project names); --allow-lint-hits only reports, for c0's old bundle, which
# names the project. The SHA-256 of every file is written to
# BASE_DIR/NAME.sha256, outside the trial directory.
#
# Refuses a BASE_DIR inside a git work tree (a solver must not find a
# repository or its history), an existing NAME, and a bundle with links.
#
# Afterwards: start the session with NAME as its working directory, keep
# its JSONL transcript, then run solver/audit.py TRANSCRIPT BASE_DIR/NAME and
# record the SHA-256 of submission/ when the solver declares it final.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
bench="$(cd "${here}/.." && pwd)"
die() { echo "prepare_trial: $*" >&2; exit 2; }

allow=0
args=()
for a in "$@"; do
    case "$a" in
        --allow-lint-hits) allow=1 ;;
        -*) die "unknown option $a" ;;
        *) args+=("$a") ;;
    esac
done
[ "${#args[@]}" -ge 2 ] && [ "${#args[@]}" -le 3 ] || die "usage: prepare_trial.sh BASE_DIR BUNDLE_DIR [NAME] [--allow-lint-hits]"
base="${args[0]}"
bundle="${args[1]}"
name="${args[2]:-trial-$(date -u +%Y%m%dT%H%M%SZ)}"
[[ "${name}" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]] || die "NAME: letters, digits, '.', '_' and '-' only"
[ -d "${bundle}" ] || die "no bundle at ${bundle}"
[ -f "${bundle}/TASK.md" ] || die "${bundle} has no TASK.md: is it a hand-off bundle?"
[ -z "$(find "${bundle}" -type l -print -quit)" ] || die "the bundle contains links; refusing"

mkdir -p "${base}"
base="$(cd "${base}" && pwd -P)"
if git -C "${base}" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    die "${base} is inside a git work tree; choose a directory outside any repository"
fi
trial="${base}/${name}"
[ ! -e "${trial}" ] || die "${trial} exists"

mkdir -p "${trial}/bundle" "${trial}/submission" "${trial}/work"
cp -R "${bundle}/." "${trial}/bundle/"
sed '1{/SPDX-License-Identifier/d}' "${here}/INSTRUCTIONS.md" >"${trial}/INSTRUCTIONS.md"
sed '1{/SPDX-License-Identifier/d}' "${here}/NOTES.template.md" >"${trial}/submission/NOTES.md"
chmod -R a-w "${trial}/bundle" "${trial}/INSTRUCTIONS.md"

lint=(python3 -I "${bench}/bench/handoff_lint.py" "${trial}")
if [ "${allow}" = 1 ]; then lint+=(--report-only); fi
if ! "${lint[@]}"; then
    chmod -R u+w "${trial}"
    rm -rf "${trial}"
    die "the trial directory failed the hand-off lint; removed"
fi

(cd "${trial}" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum) >"${base}/${name}.sha256"
echo "trial directory: ${trial}"
echo "file hashes:     ${base}/${name}.sha256 ($(wc -l <"${base}/${name}.sha256") files)"
echo "next: start the solver session with ${trial} as its working directory; afterwards"
echo "      python3 ${here}/audit.py TRANSCRIPT.jsonl ${trial}"
