#!/usr/bin/env bash
# Usage: shoot-woodblock.sh TIME...  Renders stills of the woodblock demo to shots/.
cd "$(dirname "$0")" || exit 1
profile=$(mktemp -d); trap 'rm -rf "$profile"' EXIT
for time in "$@"; do
  timeout 90 chromium --headless=new --user-data-dir="$profile" --use-angle=gl --enable-gpu --ignore-gpu-blocklist \
    --hide-scrollbars --window-size=1280,720 --enable-logging=stderr --screenshot="$PWD/shots/w_${time}.png" \
    "file://$PWD/woodblock.html?t=$time" 2>&1 | grep -E "CONSOLE"
done
