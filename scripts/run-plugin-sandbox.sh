#!/usr/bin/env bash
# Launch a completely separate, isolated Asagiri desktop app + daemon with the
# sample Wasm plugins of a sibling ../asagiri-plugins folder (or ASAGIRI_PLUGIN_CATALOG)
# available in Plugins -> Catalog (never touches ~/.asagiri). This repository does not
# provide those sample plugins; point ASAGIRI_PLUGIN_CATALOG at your own plugin folders.
# No plugin directory is configured, so nothing is fetched from any network directory.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ASAGIRI="$ROOT/target/debug/asagiri"
SANDBOX="${ASAGIRI_SANDBOX_DIR:-${TMPDIR:-/tmp}/asagiri-plugin-sandbox-$(id -u)}"

if [[ ! -x "$ASAGIRI" ]]; then
  echo "Building asagiri..."
  (cd "$ROOT" && cargo build -p asagiri)
fi

export HOME="$SANDBOX/home"
export ASAGIRI_SOCKET="$SANDBOX/asagiri.sock"
export ASAGIRI_NO_FINDER=1
export ASAGIRI_PLUGIN_CATALOG="${ASAGIRI_PLUGIN_CATALOG:-$ROOT/../asagiri-plugins}"
unset ASAGIRI_PLUGIN_DIRECTORY_URL ASAGIRI_PLUGIN_DIRECTORY_KEYS
if [[ ! -d "$ASAGIRI_PLUGIN_CATALOG" ]]; then
  echo "No plugin folders at $ASAGIRI_PLUGIN_CATALOG (not part of this repository)." >&2
  echo "Set ASAGIRI_PLUGIN_CATALOG to a folder holding plugin folders." >&2
  exit 1
fi
mkdir -p "$SANDBOX"
chmod 700 "$SANDBOX"
mkdir -p "$HOME/.asagiri"

# Start isolated daemon if not already running on this sandbox socket.
if ! curl -fsS --unix-socket "$ASAGIRI_SOCKET" http://asagiri/_ping >/dev/null 2>&1; then
  rm -f "$ASAGIRI_SOCKET"
  nohup "$ASAGIRI" daemon >"$SANDBOX/daemon.log" 2>&1 &
  echo $! >"$SANDBOX/daemon.pid"
  for _ in $(seq 1 50); do
    if [[ -S "$ASAGIRI_SOCKET" ]] && curl -fsS --unix-socket "$ASAGIRI_SOCKET" http://asagiri/_ping >/dev/null 2>&1; then
      break
    fi
    sleep 0.1
  done
fi

echo "Isolated Asagiri plugin sandbox running:"
echo "  HOME:    $HOME"
echo "  SOCKET:  $ASAGIRI_SOCKET"
echo "  CATALOG: $ASAGIRI_PLUGIN_CATALOG"
echo "Turn on Settings -> Appearance -> Plugins, then open Plugins -> Catalog to install and test them."

exec "$ASAGIRI" ui
