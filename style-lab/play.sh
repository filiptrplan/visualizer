#!/usr/bin/env bash
# Opens the visualizer demo in its own window, on the NVIDIA GPU when there is one.
# Chromium only honours the NVIDIA offload through X11, not native Wayland.
here=$(cd "$(dirname "$0")" && pwd)
run=(); command -v nvidia-offload >/dev/null && [ -n "$DISPLAY" ] && run=(nvidia-offload) && set -- --ozone-platform=x11 "$@"
exec "${run[@]}" chromium --user-data-dir="${XDG_CACHE_HOME:-$HOME/.cache}/visualizer-demo" --no-first-run --no-default-browser-check \
  --use-angle=gl --ignore-gpu-blocklist --allow-file-access-from-files --app="file://$here/world.html" "$@"
