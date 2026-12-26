#!/usr/bin/env bash
# Usage: shoot3d.sh TIME...  Renders stills of the 3D demo to shots/, three at a time.
cd "$(dirname "$0")" || exit 1
run=(); command -v nvidia-offload >/dev/null && run=(nvidia-offload)
shoot() { local p; p=$(mktemp -d); timeout 40 "${run[@]}" chromium --headless=new --user-data-dir="$p" --use-angle=gl --enable-gpu --ignore-gpu-blocklist --hide-scrollbars \
  --window-size=1280,720 --enable-logging=stderr --screenshot="$PWD/shots/d_$1.png" "file://$PWD/woodblock3d.html?t=$1" 2>&1 | grep -E "CONSOLE" | cut -c1-900; rm -rf "$p"; }
for time in "$@"; do shoot "$time" & while (( $(jobs -rp | wc -l) >= 3 )); do wait -n; done; done; wait
