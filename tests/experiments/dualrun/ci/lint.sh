#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# The quick job: syntax, SPDX lines, unit tests, then the synthetic tests (volumes made
# with mkfs.ntfs and mkfs.vfat, device-mapper views on loop devices). No KVM
# and no Microsoft software.
#
#   lint.sh OUT_DIR
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
out="${1:?out directory}"
mkdir -p "$out"

echo "== syntax"
python3 -m compileall -q "$here"
if [ -f "$here/tur-dualrun" ]; then python3 -m py_compile "$here/tur-dualrun"; fi
find "$here" -name '__pycache__' -prune -exec rm -rf {} +
for f in "$here"/ci/*.sh; do bash -n "$f"; done

echo "== SPDX lines"
missing=0
while IFS= read -r f; do
  if ! head -n 3 "$f" | grep -q 'SPDX-License-Identifier:'; then
    echo "no SPDX line: $f"; missing=1
  fi
done < <(find "$here" -type f ! -name '*.pyc' ! -path '*/__pycache__/*')
[ "$missing" = 0 ]

echo "== PowerShell (the agent and the scripts sent to it, parsed only)"
python3 -B - "$here/ci" <<'PY'
import pathlib, sys, tempfile
sys.path.insert(0, sys.argv[1])
import preflight
with tempfile.TemporaryDirectory() as folder:
    result = preflight.check_powershell(pathlib.Path(folder))
print(result)
sys.exit(0 if result["ok"] else 1)
PY

echo "== unit tests (the hibernation file's states, the watchdog's decision, the medium comparison, the heartbeat,"
echo "   the targeted cleanup, the run's last step, the resume matrix's and the clock run's bookkeeping, the register capture of a stalled start,"
echo "   the phased run end to end with stand-ins for QEMU, the launcher and GitHub)"
for t in test_ntfs test_watchdog test_heartbeat test_cleanup test_outcome test_matrix test_clock test_stallcpu test_phases; do
  python3 -B "$here/ci/$t.py"
done

echo "== synthetic tests"
if [ -f "$here/ci/synthetic.py" ]; then
  sudo -E python3 "$here/ci/synthetic.py" "$out"
  sudo chown -R "$(id -u):$(id -g)" "$out"
else
  echo "not present yet"
fi
