#!/usr/bin/env bash
# Usage: shoot.sh TIME [STYLE...]  Renders stills of the given styles to shots/.
cd "$(dirname "$0")" || exit 1
time=$1; shift
profile=$(mktemp -d); trap 'rm -rf "$profile"' EXIT
for style in "${@:-1}"; do
  timeout 90 chromium --headless=new --user-data-dir="$profile" --use-angle=gl --enable-gpu --ignore-gpu-blocklist \
    --hide-scrollbars --window-size=1280,720 --enable-logging=stderr --screenshot="$PWD/shots/s${style}_t${time}.png" \
    "file://$PWD/index.html?style=$style&t=$time" 2>&1 | grep -E "CONSOLE|written|SwiftShader"
done
