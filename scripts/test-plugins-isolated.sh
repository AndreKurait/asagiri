#!/usr/bin/env bash
# Isolated end-to-end smoke test for Asagiri plugins (never touches ~/.asagiri).
# Needs the container-radar sample plugin, which this repository does not provide:
# set ASAGIRI_TEST_PLUGIN to its folder (default: a sibling ../asagiri-plugins checkout).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ASAGIRI="$ROOT/target/debug/asagiri"
PLUGIN="${ASAGIRI_TEST_PLUGIN:-$ROOT/../asagiri-plugins/container-radar}"
if [[ ! -f "$PLUGIN/asagiri-plugin.toml" ]]; then
  echo "No container-radar plugin at $PLUGIN (not part of this repository); set ASAGIRI_TEST_PLUGIN." >&2
  exit 1
fi
TMP="$(mktemp -d "${TMPDIR:-/tmp}/asagiri-plugins-iso.XXXXXX")"

cleanup() {
  if [[ -n "${DAEMON_PID:-}" ]]; then
    kill "$DAEMON_PID" 2>/dev/null || true
    wait "$DAEMON_PID" 2>/dev/null || true
  fi
  rm -rf "$TMP"
}
trap cleanup EXIT

export HOME="$TMP/home"
export ASAGIRI_SOCKET="$TMP/asagiri.sock"
export ASAGIRI_NO_FINDER=1
unset ASAGIRI_PLUGIN_DIRECTORY_URL ASAGIRI_PLUGIN_DIRECTORY_KEYS
mkdir -p "$HOME/.asagiri"

echo "==> 1. Validate manifest (asagiri plugin check)"
"$ASAGIRI" plugin check "$PLUGIN"

echo "==> 2. Start isolated asagiri daemon in $TMP"
"$ASAGIRI" daemon >"$TMP/daemon.log" 2>&1 &
DAEMON_PID=$!

for _ in $(seq 1 50); do
  if [[ -S "$ASAGIRI_SOCKET" ]] && curl -fsS --unix-socket "$ASAGIRI_SOCKET" http://asagiri/_ping >/dev/null 2>&1; then
    break
  fi
  sleep 0.1
done

echo "==> 3. Install container-radar Wasm plugin"
"$ASAGIRI" plugin install "$PLUGIN" --yes

echo "==> 4. List plugins (asagiri plugin ls)"
"$ASAGIRI" plugin ls

echo "==> 5. Run plugin CLI command (asagiri plugin container-radar summary)"
"$ASAGIRI" plugin container-radar summary

echo "==> 6. Run page job via /asagiri/plugins/container-radar/job"
PAGE_RES="$(curl -fsS --unix-socket "$ASAGIRI_SOCKET" -X POST \
  -H 'Content-Type: application/json' \
  -d '{"kind":"page","page":"overview"}' \
  http://asagiri/asagiri/plugins/container-radar/job)"
grep -q '"Container Radar"' <<<"$PAGE_RES" || { echo "FAIL: unexpected page response: $PAGE_RES"; exit 1; }
echo "  page job ok: Container Radar rendered"

echo "==> 7. Verify before-pull check blocks :latest"
HTTP_CODE="$(curl -sS -o "$TMP/pull.out" -w '%{http_code}' --unix-socket "$ASAGIRI_SOCKET" \
  -X POST 'http://asagiri/images/create?fromImage=nginx&tag=latest')"
if [[ "$HTTP_CODE" != "403" ]]; then
  echo "FAIL: expected 403 for blocked :latest pull, got $HTTP_CODE: $(cat "$TMP/pull.out")"
  exit 1
fi
echo "  before-pull check ok (403): $(cat "$TMP/pull.out")"

echo "==> 8. Check activity log (asagiri plugin activity)"
"$ASAGIRI" plugin activity

echo "==> 9. Remove plugin"
"$ASAGIRI" plugin rm container-radar
"$ASAGIRI" plugin ls

echo "PASS: isolated plugin end-to-end test succeeded"
