#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#
# Download Microsoft's evaluation medium from Microsoft's own server onto the
# runner's temporary disk, and record its name, size and SHA-256, and whether
# that is the ISO whose terms were read (ci/accepted-medium.json). A different
# ISO is recorded, not refused: Microsoft refreshes the build. The licence
# text inside it is what must match; the workflow compares it after terms.py
# (ci/medium.py licence), before anything is installed.
#
#   fetch-windows.sh URL DEST.iso MEDIA.json
#
# The medium is never committed, cached or uploaded: it stays in DEST and
# dies with the runner. Only MEDIA.json (facts about it) is kept.
set -euo pipefail
url="$1"; dest="$2"; facts="$3"
here="$(cd "$(dirname "$0")" && pwd)"

final=$(curl -sIL -o /dev/null -w '%{url_effective}' --max-time 60 "$url")
host=$(printf '%s' "$final" | sed -E 's#^https?://([^/]+)/.*#\1#')
case "$host" in
  *.microsoft.com) ;;
  *) echo "refusing: the link leads to $host, not to a microsoft.com server" >&2; exit 2 ;;
esac
echo "medium: $final"
mkdir -p "$(dirname "$dest")"
start=$(date +%s)
# A stalled transfer (under 1 MiB/s for two minutes) is aborted and resumed, not waited for.
# curl's own --retry does not cover a transfer that the server closes half way (exit 18: run
# 51240412225 lost its medium at 45 % and with it the whole run), so the transfer is resumed here,
# at most five times, from the bytes already on disk (-C -). The hash check below still decides
# whether the file is the accepted medium.
attempt=1
until curl -L --fail --retry 5 --retry-delay 10 --connect-timeout 30 --speed-limit 1048576 --speed-time 120 \
  -C - -o "$dest" "$final"; do
  code=$?
  if [ "$attempt" -ge 5 ]; then
    echo "the download failed $attempt times (curl's last exit code: $code)" >&2
    exit "$code"
  fi
  attempt=$((attempt + 1))
  echo "the download stopped (curl's exit code: $code); resuming, attempt $attempt of 5" >&2
  sleep 15
done
secs=$(( $(date +%s) - start ))
bytes=$(stat -c %s "$dest")
sha=$(sha256sum "$dest" | cut -d' ' -f1)
python3 - "$url" "$final" "$bytes" "$sha" "$secs" > "$facts" <<'PY'
import json, sys, time
url, final, size, sha, secs = sys.argv[1:6]
print(json.dumps({
    "link": url, "resolved": final, "name": final.rsplit("/", 1)[-1],
    "bytes": int(size), "sha256": sha, "download_seconds": int(secs),
    "fetched_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
}, indent=2))
PY
python3 "$here/medium.py" iso "$facts" "$here/accepted-medium.json" \
  || echo "note: the ISO's hash could not be compared with ci/accepted-medium.json"
cat "$facts"
