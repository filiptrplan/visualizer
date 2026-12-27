#!/usr/bin/env bash
# Opens the visualizer in its own window, listening to whatever the speakers play.
# With --file it opens without the listener and plays the test song instead.
# The nix package sets VISUALIZER_LISTENER to a listener that is already built.
here=$(cd "$(dirname "$0")" && pwd)
url="file://$here/world.html"
if [ "$1" = --file ]; then shift; else
  listener=$here/../listener
  build() { cargo build --release --quiet --manifest-path "$listener/Cargo.toml"; }
  program=${VISUALIZER_LISTENER:-$listener/target/release/listener}
  if [ -z "$VISUALIZER_LISTENER" ] && { [ ! -x "$program" ] || [ -n "$(find "$listener/src" "$listener/Cargo.toml" -newer "$program" -print -quit)" ]; }; then
    echo "Building the listener..."
    # Falls back to nix when the installed cargo doesn't run.
    if cargo --version >/dev/null 2>&1; then build; else
      nix shell nixpkgs#cargo nixpkgs#rustc -c cargo build --release --quiet --manifest-path "$listener/Cargo.toml"
    fi || { echo "The listener didn't build." >&2; exit 1; }
  fi
  # It prints its address, then stops by itself once the window has been closed for 20 seconds.
  read -r url < <(setsid "$program" $LISTENER_ARGS 2>"${XDG_RUNTIME_DIR:-/tmp}/visualizer-listener.log")
  [ -n "$url" ] || { echo "The listener didn't start." >&2; exit 1; }
fi
# Chromium only honours the NVIDIA offload through X11, not native Wayland.
run=(); command -v nvidia-offload >/dev/null && [ -n "$DISPLAY" ] && run=(nvidia-offload) && set -- --ozone-platform=x11 "$@"
exec "${run[@]}" chromium --user-data-dir="${XDG_CACHE_HOME:-$HOME/.cache}/visualizer-demo" --no-first-run --no-default-browser-check \
  --use-angle=gl --ignore-gpu-blocklist --allow-file-access-from-files --app="$url" "$@"
