#!/bin/sh
# Which builder `asagiri build` uses, on a real engine with a fresh state:
# Forge, Asagiri's own build engine, is on by default; `asagiri builder use
# forge|buildkit` switches it and it stays (`asagiri`, Forge's name before, is
# still taken); `asagiri build --builder forge|asagiri|buildkit` picks one for one
# build; ASAGIRI_NATIVE_BUILD picks one for a terminal. The first one
# given wins: --builder, then ASAGIRI_NATIVE_BUILD, then the setting. Who built
# each image is read from the engine's build-path record
# (`GET /asagiri/build-path?image=`: `native`, `fallback <reason>`, or none for
# a plain BuildKit build). Every build has a RUN of its own, so no image is
# one an earlier build made.
#
# Runs where a Asagiri engine and its docker CLI are (the engine's test
# container, or a client sharing its socket), on an engine nobody has
# switched yet:
#   BASE=alpine:latest@sha256:... sh tests/asagiri-builder-switch.sh
# Leaves the setting as it found it (Forge) and removes its images.
set -u
ASAGIRI=${ASAGIRI:-asagiri}
BASE=${BASE:-alpine:latest}
SOCK=${ASAGIRI_SOCKET:-${DOCKER_HOST#unix://}}
W=$(mktemp -d "${WORK:-/tmp}/kbs.XXXXXX")
unset ASAGIRI_NATIVE_BUILD
PASS=0; FAIL=0
ok() { PASS=$((PASS + 1)); echo "  ok   $1"; }
bad() { FAIL=$((FAIL + 1)); echo "  FAIL $1"; [ -n "${2:-}" ] && sed 's/^/       /' "$2" | tail -8; return 0; }

# path ID: the engine's build-path record of an image, or "none".
path() {
  r=$(curl -s --unix-socket "$SOCK" -w '\n%{http_code}' "http://d/asagiri/build-path?image=$1")
  case $r in *404) echo none ;; *) echo "$r" | head -1 ;; esac
}

# build NAME [asagiri build flags...]: P = its build-path record, L = its log.
# KENV: environment for that one build (ASAGIRI_NATIVE_BUILD=...).
KENV=
build() {
  n=$1; shift
  d=$W/$n; mkdir -p "$d"; printf 'FROM %s\nRUN echo %s-%s > /x\n' "$BASE" "$n" "$$" > "$d/Dockerfile"
  L=$d/log; P=failed
  # shellcheck disable=SC2086
  if env $KENV "$ASAGIRI" build "$@" --iidfile "$d/iid" -t "kbs-$n:1" "$d" > "$L" 2>&1; then P=$(path "$(cat "$d/iid")"); fi
}
expect() { # NAME WANT (native | not-native)
  case "$2:$P" in
    native:native) ok "$1: built by Forge" ;;
    not-native:failed|native:*) bad "$1: wanted $2, record: $P" "$L" ;;
    not-native:native) bad "$1: built natively, wanted BuildKit" "$L" ;;
    not-native:*) ok "$1: built by BuildKit ($P)" ;;
  esac
}
no_fallback_line() { if grep -q "falling back to BuildKit" "$L"; then bad "$1: a fallback line, but nothing was handed over" "$L"; else ok "$1: no fallback line"; fi; }
setting() { curl -s --unix-socket "$SOCK" http://d/asagiri/builder | python3 -c 'import json,sys; print(json.load(sys.stdin)["native"])'; }

echo "== a fresh engine: Forge"
s=$("$ASAGIRI" builder 2>&1)
case $s in "asagiri build uses Forge"*) ok "asagiri builder says Forge" ;; *) bad "asagiri builder says: $s"; echo "not a fresh engine (or switched off already): stopping"; exit 1 ;; esac
[ "$(setting)" = True ] && ok "GET /asagiri/builder: native true" || bad "GET /asagiri/builder: native $(setting)"
build fresh; expect "fresh state" native
build fresh-unsupported --add-host a:192.0.2.1; expect "fresh state, a flag only BuildKit takes" not-native
grep -qxF "falling back to BuildKit: --add-host" "$L" && [ "$P" = "fallback --add-host" ] && ok "fresh state: the fallback says why and is recorded" || bad "fresh state: fallback line/record ($P)" "$L"

echo "== asagiri builder use forge"
s=$("$ASAGIRI" builder use forge 2>&1)
case $s in "Set: asagiri build uses Forge"*) ok "use forge says what it set" ;; *) bad "use forge says: $s" ;; esac
[ "$(setting)" = True ] && ok "GET /asagiri/builder: native true" || bad "GET /asagiri/builder: native $(setting)"
case $("$ASAGIRI" builder 2>&1) in "asagiri build uses Forge, Asagiri's own build engine."*) ok "asagiri builder says Forge" ;; *) bad "asagiri builder: $("$ASAGIRI" builder 2>&1)" ;; esac
build on; expect "switched on" native
if grep -q "^building with" "$L"; then bad "the builder line went to a log file" "$L"; else ok "no builder line when the output is not a terminal"; fi
build on-buildkit --builder buildkit; expect "switched on, --builder buildkit" not-native
KENV=ASAGIRI_NATIVE_BUILD=0; build on-env0; KENV=; expect "switched on, ASAGIRI_NATIVE_BUILD=0" not-native
KENV=ASAGIRI_NATIVE_BUILD=0; build on-env0-flag --builder asagiri; KENV=; expect "ASAGIRI_NATIVE_BUILD=0 and --builder asagiri: the flag wins" native
build on-unsupported --add-host a:192.0.2.1; expect "switched on, a flag only BuildKit takes" not-native
grep -qxF "falling back to BuildKit: --add-host" "$L" && [ "$P" = "fallback --add-host" ] && ok "switched on: the fallback says why and is recorded" || bad "switched on: fallback line/record ($P)" "$L"
d=$W/quiet; mkdir -p "$d"; printf 'FROM %s\nRUN echo quiet-%s > /x\n' "$BASE" "$$" > "$d/Dockerfile"
out=$("$ASAGIRI" build -q -t kbs-quiet:1 "$d" 2>"$d/err")
case $out in sha256:*) [ ! -s "$d/err" ] && ok "-q: the image id only" || bad "-q: stderr not empty" "$d/err" ;; *) bad "-q printed: $out" ;; esac
if command -v script >/dev/null 2>&1; then
  d=$W/tty; mkdir -p "$d"; printf 'FROM %s\nRUN echo tty-%s > /x\n' "$BASE" "$$" > "$d/Dockerfile"
  script -qec "$ASAGIRI build --progress=plain -t kbs-tty:1 $d" /dev/null > "$d/log" 2>&1
  grep -q "building with Forge" "$d/log" && ok "at a terminal: says Forge ran" || bad "at a terminal: no builder line" "$d/log"
  script -qec "$ASAGIRI build --builder buildkit --progress=plain -t kbs-tty2:1 $d" /dev/null > "$d/log2" 2>&1
  grep -q "building with BuildKit" "$d/log2" && ok "at a terminal: says BuildKit ran" || bad "at a terminal: no BuildKit line" "$d/log2"
else
  echo "  skip the terminal line (no script(1) here)"
fi

echo "== asagiri builder use buildkit"
s=$("$ASAGIRI" builder use buildkit 2>&1)
case $s in "Set: asagiri build uses BuildKit"*) ok "use buildkit says what it set" ;; *) bad "use buildkit says: $s" ;; esac
build off; expect "switched back" not-native; no_fallback_line "switched back"
build off-flag --builder forge; expect "switched off, --builder forge" native
build off-flag-asagiri --builder asagiri; expect "switched off, --builder asagiri (Forge's name before)" native
KENV=ASAGIRI_NATIVE_BUILD=1; build off-env1; KENV=; expect "switched off, ASAGIRI_NATIVE_BUILD=1" native
KENV=ASAGIRI_NATIVE_BUILD=1; build off-env1-flag --builder buildkit; KENV=; expect "ASAGIRI_NATIVE_BUILD=1 and --builder buildkit: the flag wins" not-native
build off-nonative --no-native; expect "--no-native" not-native
s=$("$ASAGIRI" builder use asagiri 2>&1)
case $s in "Set: asagiri build uses Forge"*) ok "use asagiri (Forge's name before) is still taken" ;; *) bad "use asagiri says: $s" ;; esac

echo "== docker's asagiri builder is still docker's"
"$ASAGIRI" builder --help | grep -q "^Usage:  asagiri builder" && ok "asagiri builder --help" || bad "asagiri builder --help"
"$ASAGIRI" builder prune -f > "$W/prune.log" 2>&1 && ok "asagiri builder prune -f (docker's)" || bad "asagiri builder prune -f" "$W/prune.log"

docker images --format '{{.Repository}}:{{.Tag}}' | grep '^kbs-' | xargs -r docker rmi -f >/dev/null 2>&1
rm -rf "$W"
echo "asagiri-builder-switch: $PASS passed, $FAIL failed"
[ "$FAIL" = 0 ]
