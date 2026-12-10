# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# Step timings of the exp-drvsynth workflow, so that idle time can be found.
#
#   . "$BENCH/bench/ci-steptime.sh" LABEL    first line of a step: records its
#                                           start now and its end and exit
#                                           status when the step's shell exits
#   bash ci-steptime.sh --report FILE       a Markdown table: when each step
#                                           started, how long it took, and how
#                                           long nothing recorded ran before it
#
# Writes tab-separated lines (epoch seconds, start|end, label, status) to
# $D/timings.tsv. A step that sources this file must not set its own EXIT
# trap.
if [ "${1:-}" = --report ]; then
    [ -f "${2:-}" ] || { echo "No step timings were recorded."; exit 0; }
    awk -F'\t' '
        $2 == "start" { n++; label[n] = $3; start[n] = $1; if (!t0) t0 = $1 }
        $2 == "end"   { for (i = n; i > 0; i--) if (label[i] == $3 && !(i in stop)) { stop[i] = $1; rc[i] = $4; break } }
        END {
            print "### Step timings"; print ""
            print "| Step | Starts at (s) | Took (s) | Idle before it (s) | Exit |"
            print "|---|---|---|---|---|"
            prev = t0
            for (i = 1; i <= n; i++) {
                took = (i in stop) ? stop[i] - start[i] : "?"
                printf "| %s | %d | %s | %d | %s |\n", label[i], start[i] - t0, took, start[i] - prev, (i in rc) ? rc[i] : "?"
                if (i in stop) prev = stop[i]
            }
            print ""
        }' "$2"
    exit 0
fi
_steptime_label="${1:?label}"
printf '%s\tstart\t%s\t\n' "$(date +%s)" "${_steptime_label}" >>"${D:?}/timings.tsv"
trap '_steptime_rc=$?; printf "%s\tend\t%s\t%s\n" "$(date +%s)" "${_steptime_label}" "${_steptime_rc}" >>"${D}/timings.tsv"' EXIT
