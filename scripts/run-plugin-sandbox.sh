#!/usr/bin/env bash
# Launch a completely separate, isolated Asagiri desktop app + daemon with the
# 6 bundled Wasm plugins available in Plugins -> Catalog (never touches ~/.asagiri).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ASAGIRI="$ROOT/target/debug/asagiri"
SANDBOX="${ASAGIRI_SANDBOX_DIR:-/tmp/asagiri-plugin-sandbox}"

if [[ ! -x "$ASAGIRI" ]]; then
  echo "Building asagiri..."
  (cd "$ROOT" && cargo build -p asagiri)
fi

export HOME="$SANDBOX/home"
export ASAGIRI_SOCKET="$SANDBOX/asagiri.sock"
export ASAGIRI_NO_FINDER=1
export ASAGIRI_PLUGIN_CATALOG="${ASAGIRI_PLUGIN_CATALOG:-$ROOT/../asagiri-plugins}"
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
echo "Open Plugins -> Catalog in the window to install and test all 6 Wasm plugins."

exec "$ASAGIRI" ui
