#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# windiff under Wine's master branch, before and after the fix queue, in a
# Fedora 45 container:
#
#   docker run -v CHECKOUT:/src:ro -v WORK:/work fedora:45@sha256:... \
#       bash /src/tests/experiments/windiff/ci/wine-master.sh
#
#   1. builds the pinned master, unpatched (wine-build.sh; a cached tree is
#      reused, otherwise this is the one full build of the run)
#   2. runs the check programs under it                -> results-master.json
#   3. applies only the queue's conformance tests, one patch at a time,
#      rebuilds what they touch and runs them under the unpatched Wine
#                                                       -> *.wine-unpatched.txt
#      (a test for a fix must fail here)
#   4. applies the whole queue (wine-patches/series, in order) instead, one
#      patch at a time, rebuilding after each
#   5. runs the check programs again                   -> results-patched.json
#   6. runs the conformance tests under the patched Wine -> *.wine-patched.txt
#      and leaves the test programs in evidence/winetests for the job that
#      runs the same binaries on real Windows
#   7. takes the patches out of the tree again, so that a cached tree is the
#      unpatched one
#
# One bad patch does not sink the queue: in step 3 a patch whose tests do
# not build is left out and the other tests still run; in step 4 a patch
# that does not apply is skipped, and a patch that does not build is built
# again without its tests, then left out entirely if its fix alone does not
# build either; the patches that remain are measured. Every patch's outcome
# and every step is recorded in evidence/wine-master.md with its time, as
# it happens.
#
# WINDIFF_QUEUE=none skips steps 3 to 6 (the input "queue" of the workflow).
# The job is green when the baseline ran; a patch that does not apply or
# does not build is recorded, not fatal.
set -uo pipefail
. /src/tests/experiments/windiff/ci/wine-common.sh

ev=/work/evidence
w=/work/winebuild
patches="${windiff_src}/wine-patches"
mkdir -p "${ev}"
summary="${ev}/wine-master.md"
: >"${summary}"
log() { echo "$*" | tee -a "${summary}"; }
since() { echo "$(( $(date +%s) - $1 )) s"; }
tests_glob='dlls/*/tests/*'

t0=$(date +%s)
# A hard limit on the whole build script (dnf, fetch, configure, make): the
# cold build took 819 s in run 48367695435.
timeout 3000 bash "${windiff_src}/ci/wine-build.sh" || { log "- Wine master ${WINE_MASTER:0:8}: **build failed** (wine-make-baseline.log)"; exit 1; }
windiff_user
wine="${w}/build/wine"
server="${w}/build/server/wineserver"
log "## Wine master ${WINE_MASTER:0:8} ($("${wine}" --version 2>&1 | head -n 1))"
log ""
log "- unpatched build: ok ($(since "${t0}"), including dnf, configure and make; $(cut -c7- "${ev}/wine-tree.txt" 2>/dev/null | head -n 1))"

t=$(date +%s)
run_checks master "${wine}" "${server}" "${ev}"
[ -s "${ev}/results-master.json" ] || { log "- baseline run wrote no results"; exit 1; }
log "- checks under master: $(since "${t}")"

mapfile -t series < <(grep -vE '^\s*(#|$)' "${patches}/series" 2>/dev/null)
if [ "${WINDIFF_QUEUE:-all}" = none ] && [ "${#series[@]}" -gt 0 ]; then
    log "- fix queue: left out (input queue=none; ${#series[@]} patches in the series)"
    series=()
fi
if [ "${#series[@]}" -eq 0 ]; then
    log "- fix queue: empty"
    chmod -R a+rX "${ev}"
    exit 0
fi

# The test programs a change to dlls/*/tests/*.c builds, listed for the
# Windows job (tests.txt: "PROGRAM TEST SOURCE"), with the added lines.
collect_winetests() {
    local file module name exe built
    mkdir -p "${ev}/winetests"
    git -C "${w}/src" diff -U0 -- "${tests_glob}.c" >"${ev}/winetests/added.diff"
    : >"${ev}/winetests/tests.txt"
    while read -r file; do
        [ -n "${file}" ] || continue
        module="$(echo "${file}" | cut -d/ -f2)"
        name="$(basename "${file}" .c)"
        exe="${module}_test.exe"
        built="$(find "${w}/build/dlls/${module}/tests" -name "${exe}" 2>/dev/null | head -n 1)"
        if [ -z "${built}" ]; then
            log "- conformance test ${file}: test program ${exe} was not built"
            continue
        fi
        cp "${built}" "${ev}/winetests/${exe}"
        echo "${exe} ${name} ${file}" >>"${ev}/winetests/tests.txt"
    done < <(git -C "${w}/src" diff --name-only -- "${tests_glob}.c")
    chown -R tur "${ev}/winetests"
}

# run_winetests LABEL: every test of tests.txt under the Wine built now, in
# a fresh prefix; output in winetests/PROGRAM.TEST.LABEL.txt.
run_winetests() {
    local label="$1" exe name file rc out
    local prefix="/work/prefix-winetests-${label}" cwd="/work/winetests-cwd-${label}"
    local envs=(HOME=/home/tur WINEPREFIX="${prefix}" LC_ALL=C.UTF-8 "WINEDLLOVERRIDES=mscoree,mshtml=" WINEDEBUG=-all)
    rm -rf "${prefix}" "${cwd}"
    mkdir -p "${prefix}" "${cwd}"
    chown -R tur "${prefix}" "${cwd}"
    runuser -u tur -- env "${envs[@]}" timeout 600 "${wine}" wineboot -u </dev/null >/dev/null 2>&1
    while read -r exe name file; do
        [ -n "${exe}" ] || continue
        out="${ev}/winetests/${exe}.${name}.${label}.txt"
        # stdin from /dev/null: the loop reads tests.txt from it
        (cd "${cwd}" && runuser -u tur -- env "${envs[@]}" timeout 180 "${wine}" "${ev}/winetests/${exe}" "${name}") \
            </dev/null >"${out}" 2>&1
        rc=$?
        echo "exit status ${rc}" >>"${out}"
    done <"${ev}/winetests/tests.txt"
    runuser -u tur -- env "${envs[@]}" timeout 60 "${server}" -k </dev/null >/dev/null 2>&1 || true
    python3 -I "${windiff_src}/winetest_report.py" "${ev}/winetests" "${label}" | tee -a "${summary}"
}

# make_tree LOG: incremental build, at most 15 minutes (the queue's
# rebuild took 2 s in run 48367695435); the errors go to LOG-errors.txt.
make_tree() {
    local rc=0
    timeout 900 make -C "${w}/build" -j"$(nproc)" >"${ev}/$1.log" 2>&1 || rc=$?
    [ "${rc}" = 0 ] && return 0
    {
        [ "${rc}" = 124 ] && echo "make: stopped after 900 s"
        grep -B3 -A8 -E 'error:' "${ev}/$1.log" | head -n 120
    } >"${ev}/$1-errors.txt"
    return 1
}

# has_tests PATCH: does the patch change a conformance test?
has_tests() { grep -qE '^\+\+\+ b/dlls/[^/]+/tests/' "${patches}/$1"; }

# 3. The queue's tests alone, on the unpatched Wine, one patch at a time: a
# patch whose tests do not apply or do not build is left out of this step
# and recorded; the others still run.
t=$(date +%s)
for p in "${series[@]}"; do
    has_tests "${p}" || continue
    if ! git -C "${w}/src" apply --check --include="${tests_glob}" "${patches}/${p}" 2>/dev/null; then
        log "- ${p}: its tests do not apply to the unpatched tree; left out of this step"
        continue
    fi
    git -C "${w}/src" apply --whitespace=nowarn --include="${tests_glob}" "${patches}/${p}"
    if ! make_tree "wine-make-tests-only-${p%.patch}"; then
        log "- ${p}: its tests **do not build** on the unpatched tree; left out of this step (wine-make-tests-only-${p%.patch}-errors.txt)"
        git -C "${w}/src" apply -R --whitespace=nowarn --include="${tests_glob}" "${patches}/${p}"
    fi
done
if git -C "${w}/src" diff --quiet -- "${tests_glob}.c"; then
    log "- the queue adds no conformance tests that build on the unpatched tree"
elif make_tree wine-make-tests-only; then
    log "- the queue's tests on the unpatched tree: built ($(since "${t}"))"
    collect_winetests
    log ""
    log "A test for a fix must fail here (failures in added lines), and pass under the patched Wine and on Windows."
    log ""
    run_winetests wine-unpatched
    log ""
else
    log "- the queue's tests on the unpatched tree: **do not build** ($(since "${t}"); wine-make-tests-only-errors.txt)"
fi
git -C "${w}/src" checkout -q -- .

# 4. The whole queue. Does each patch also apply to the Wine Fedora ships?
# (Only the files the patches touch are fetched.)
fedora_tree=/tmp/wine-fedora-check
rm -rf "${fedora_tree}"
have_fedora=0
mapfile -t touched < <(for p in "${series[@]}"; do sed -n 's#^+++ b/#/#p' "${patches}/${p}"; done | sort -u)
if [ "${#touched[@]}" -gt 0 ] &&
    git init -q "${fedora_tree}" && git -C "${fedora_tree}" remote add origin "${WINE_REPO}" &&
    git -C "${fedora_tree}" sparse-checkout set --no-cone "${touched[@]}" &&
    timeout 300 git -C "${fedora_tree}" fetch -q --depth 1 --filter=blob:none origin "${WINE_FEDORA_TAG}" 2>/dev/null &&
    git -C "${fedora_tree}" checkout -q FETCH_HEAD; then
    have_fedora=1
fi

# Each patch is applied whole and the tree rebuilt (seconds with the cached
# tree); a patch that does not build is tried without its tests, then left
# out. The patches after it are still applied and measured.
applied=()
dropped=()
for p in "${series[@]}"; do
    t=$(date +%s)
    if ! git -C "${w}/src" apply --check "${patches}/${p}" 2>"${ev}/apply-${p}.log"; then
        note="**does NOT apply to master**: left out ($(head -n 1 "${ev}/apply-${p}.log"))"
        dropped+=("${p}")
    else
        git -C "${w}/src" apply --whitespace=nowarn "${patches}/${p}"
        if make_tree "wine-make-${p%.patch}"; then
            note="applied to master, builds ($(since "${t}"))"
            applied+=("${p}")
        else
            fix_builds=0
            if has_tests "${p}"; then
                git -C "${w}/src" apply -R --whitespace=nowarn --include="${tests_glob}" "${patches}/${p}"
                make_tree "wine-make-${p%.patch}-fix-only" && fix_builds=1
            fi
            if [ "${fix_builds}" = 1 ]; then
                note="applied to master; the fix builds, **its tests do not** and were left out ($(since "${t}"); wine-make-${p%.patch}-errors.txt)"
                applied+=("${p}")
            else
                git -C "${w}/src" apply -R --whitespace=nowarn --exclude="${tests_glob}" "${patches}/${p}" 2>/dev/null || true
                note="applies to master but **does not build**: left out ($(since "${t}"); wine-make-${p%.patch}-errors.txt)"
                dropped+=("${p}")
            fi
        fi
    fi
    if [ "${have_fedora}" = 1 ]; then
        if git -C "${fedora_tree}" apply --check "${patches}/${p}" 2>/dev/null; then
            git -C "${fedora_tree}" apply --whitespace=nowarn "${patches}/${p}"
            note="${note}; applies to ${WINE_FEDORA_NAME}"
        else
            note="${note}; does not apply to ${WINE_FEDORA_NAME}"
        fi
    fi
    log "- ${p}: ${note}"
done
rm -rf "${fedora_tree}"
# For diff.py --kept: the predictions of a patch left out are not judged.
printf '%s\n' "${applied[@]}" >"${ev}/patches-kept.txt"
git -C "${w}/src" diff --stat >"${ev}/patched-diffstat.txt"
git -C "${w}/src" diff -U0 -- "${tests_glob}.c" >"${ev}/patched-tests.diff"

t=$(date +%s)
built=0
with_tests=0
if [ "${#applied[@]}" -eq 0 ]; then
    log "- no patch applies and builds: nothing to measure"
elif make_tree wine-make-patched; then
    log "- patched build: ok ($(since "${t}")), ${#applied[@]} of ${#series[@]} patches: ${applied[*]}"
    [ "${#dropped[@]}" -gt 0 ] && log "- left out: ${dropped[*]}"
    built=1
    git -C "${w}/src" diff --quiet -- "${tests_glob}.c" || with_tests=1
else
    log "- patched build with the patches that built one by one: **FAILED** ($(since "${t}"); wine-make-patched-errors.txt)"
    head -n 40 "${ev}/wine-make-patched-errors.txt" 2>/dev/null || true
fi

if [ "${built}" = 1 ]; then
    git -C "${w}/src" diff --stat >"${ev}/patched-diffstat-built.txt"
    t=$(date +%s)
    run_checks patched "${wine}" "${server}" "${ev}"
    log "- checks under master with the queue: $(since "${t}")"
    if [ "${with_tests}" = 1 ]; then
        collect_winetests
        log ""
        run_winetests wine-patched
        log ""
    fi
fi

# Back to the unpatched tree for the cache.
git -C "${w}/src" checkout -q -- . && git -C "${w}/src" clean -fdq
chmod -R a+rX "${ev}" "${w}"
exit 0
