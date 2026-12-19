#!/bin/bash
# Checks the packages build.sh made, without touching this machine's own Asagiri:
#   DOCKER_HOST=unix:///run/asagiri/docker.sock packaging/linux/test.sh <outdir> [docker CLI] [static docker CLI dir]
# Needs any Docker-compatible engine (Asagiri itself works) and, for the package
# listings, dpkg-deb and rpm on this machine.
# For each of asagiri-lite and asagiri:
# 1. lists the .deb and .rpm and their scripts;
# 2. in a privileged Ubuntu container: installs the .deb, starts the engine the
#    way the unit would (no systemd there), runs a container through it (the
#    full package with its own docker on PATH; lite with the static CLI dir
#    given as the 3rd argument), then removes and purges the package;
# 3. in a Fedora container: installs, verifies and removes the .rpm.
# Exit status is the number of failed checks.
set -u
out=$(cd "$1" && pwd) docker=${2:-docker} clidir=${3:-}
fail=0
# Scratch files of this run's own, not fixed names in /tmp another user could plant.
tmp=$(mktemp -d)
containers=()
# Called by the EXIT trap.
# shellcheck disable=SC2329
cleanup() {
  for container in "${containers[@]}"; do $docker rm -fv "$container" >/dev/null 2>&1 || true; done
  rm -rf "$tmp"
}
trap cleanup EXIT
ok() { echo "  [ok]   $1"; }
bad() { echo "  [FAIL] $1"; fail=$((fail + 1)); }
check() { if eval "$2" >/dev/null 2>&1; then ok "$1"; else bad "$1"; fi; }
step() { # container name command
  if $docker exec "$1" bash -c "$3" >"$tmp/step.log" 2>&1; then ok "$2"; else bad "$2"; sed 's/^/         /' "$tmp/step.log" | tail -5; fi
}

test_package() { # name full(0|1)
  local name=$1 full=$2
  local deb rpm; deb=$(ls "$out"/"${name}"_*.deb) rpm=$(ls "$out"/"${name}"-[0-9]*.rpm)
  echo
  echo "#### $name"
  echo "== packages"
  dpkg-deb -I "$deb" | sed -n '2,9p' | sed 's/^/     /'
  check "deb lists asagiri, asagiri-init, asagiri-forge, unit, copyright" "dpkg-deb -c '$deb' | grep -q 'usr/bin/asagiri$' && dpkg-deb -c '$deb' | grep -q usr/bin/asagiri-init && dpkg-deb -c '$deb' | grep -q usr/bin/asagiri-forge && dpkg-deb -c '$deb' | grep -q lib/systemd/system/asagiri.service && dpkg-deb -c '$deb' | grep -q usr/share/doc/$name/copyright"
  check "deb requires the system CA bundle" "dpkg-deb -f '$deb' Depends | tr ',' '\n' | grep -Eq '^[[:space:]]*ca-certificates[[:space:]]*$'"
  check "deb carries LICENSE and NOTICE" "dpkg-deb -c '$deb' | grep -q usr/share/doc/$name/LICENSE && dpkg-deb -c '$deb' | grep -q usr/share/doc/$name/NOTICE"
  if [ "$full" = 1 ]; then
    check "deb carries docker, compose, buildx" "dpkg-deb -c '$deb' | grep -q usr/libexec/asagiri/bin/docker && dpkg-deb -c '$deb' | grep -q usr/libexec/asagiri/cli-plugins/docker-compose && dpkg-deb -c '$deb' | grep -q usr/libexec/asagiri/cli-plugins/docker-buildx && ! dpkg-deb -c '$deb' | grep -q usr/lib/docker/"
    if dpkg-deb -c "$deb" 2>/dev/null | grep -q 'usr/lib/asagiri/asagiri-window$'; then
      check "deb recommends GTK and WebKitGTK without hard-requiring them" "! dpkg-deb -f '$deb' Depends | grep -E -q 'gtk|webkit2gtk' && dpkg-deb -f '$deb' Recommends | grep -q 'libgtk-3-0' && dpkg-deb -f '$deb' Recommends | grep -q 'libwebkit2gtk-4.1-0'"
    fi
  else
    check "deb carries no docker CLI" "! dpkg-deb -c '$deb' | grep -q libexec/asagiri"
  fi
  check "deb maintainer scripts" "rm -rf '$tmp/deb-ctl' && dpkg-deb -e '$deb' '$tmp/deb-ctl' && test -x '$tmp/deb-ctl/postinst' -a -x '$tmp/deb-ctl/prerm' -a -x '$tmp/deb-ctl/postrm'"
  check "deb removal forgets the firewalld zone and policy" "grep -q -- '--delete-policy=asagiri-forwarding' '$tmp/deb-ctl/postrm' && grep -q -- '--delete-zone=asagiri' '$tmp/deb-ctl/postrm'"
  rpm -qpi "$rpm" 2>/dev/null | grep -E '^(Name|Version|Release|Architecture|License|Size|Summary)' | sed 's/^/     /'
  check "rpm lists asagiri, asagiri-init, asagiri-forge, unit, licences" "rpm -qpl '$rpm' | grep -q '^/usr/bin/asagiri$' && rpm -qpl '$rpm' | grep -q /usr/bin/asagiri-init && rpm -qpl '$rpm' | grep -q /usr/bin/asagiri-forge && rpm -qpl '$rpm' | grep -q /usr/lib/systemd/system/asagiri.service && rpm -qpl '$rpm' | grep -q LICENSE && rpm -qpl '$rpm' | grep -q NOTICE"
  check "rpm removal forgets the firewalld zone and policy" "rpm -qp --scripts '$rpm' | grep -q -- '--delete-policy=asagiri-forwarding' && rpm -qp --scripts '$rpm' | grep -q -- '--delete-zone=asagiri'"
  check "rpm declares the bounded GNU engine dependencies" "rpm -qp --requires '$rpm' | grep -q '^glibc.* >= 2.34$' && rpm -qp --requires '$rpm' | grep -q '^libgcc' && ! rpm -qp --requires '$rpm' | grep -v -E '^(rpmlib|shadow-utils|/bin/sh|/usr/sbin/update-alternatives|rtld|glibc|libgcc|ca-certificates)'"
  check "rpm requires the system CA bundle" "rpm -qp --requires '$rpm' | grep -Fxq ca-certificates"
  if [ "$full" = 1 ] && rpm -qpl "$rpm" | grep -q '^/usr/lib/asagiri/asagiri-window$'; then
    check "rpm recommends GTK and WebKitGTK without hard-requiring them" "! rpm -qp --requires '$rpm' | grep -E -q 'gtk|webkit2gtk' && rpm -qp --recommends '$rpm' | grep -qx 'gtk3' && rpm -qp --recommends '$rpm' | grep -qx 'webkit2gtk4.1'"
  fi
  check "rpm scripts: pre, post, preun, postun" "rpm -qp --scripts '$rpm' | grep -q preinstall && rpm -qp --scripts '$rpm' | grep -q postinstall && rpm -qp --scripts '$rpm' | grep -q preuninstall && rpm -qp --scripts '$rpm' | grep -q postuninstall"

  echo "== .deb in a privileged Ubuntu container"
  local c=asagiri-deb-test-$name-$$ debname; debname=$(basename "$deb")
  containers+=("$c")
  local climount=()
  [ -n "$clidir" ] && climount=(-v "$(cd "$clidir" && pwd):/opt/docker:ro")
  $docker rm -f "$c" >/dev/null 2>&1
  # A fresh volume avoids nesting overlayfs in the container's writable
  # layer. Mount its parent so purge can remove the engine's data directory.
  $docker run -d --name "$c" --privileged --tmpfs /run --tmpfs /tmp -v /var/lib -v "$out:/pkg:ro" "${climount[@]}" "${ASAGIRI_CI_DEB_IMAGE:-ubuntu:24.04}" sleep infinity >/dev/null
  step "$c" "install deb with dependencies" "apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends /pkg/$debname"
  step "$c" "system CA bundle installed" "test -s /etc/ssl/certs/ca-certificates.crt"
  step "$c" "/usr/bin/asagiri, asagiri-init, unit, copyright" "test -x /usr/bin/asagiri -a -x /usr/bin/asagiri-init -a -f /lib/systemd/system/asagiri.service -a -f /usr/share/doc/$name/copyright"
  step "$c" "group asagiri made by postinst" "getent group asagiri"
  step "$c" "engine starts as the unit would" "mkdir -p /run/asagiri /var/lib/asagiri-daemon && chmod 755 /run/asagiri && (ASAGIRI_SOCKET=/run/asagiri/docker.sock ASAGIRI_SOCKET_GROUP=asagiri HOME=/var/lib/asagiri-daemon nohup /usr/bin/asagiri daemon >/var/log/asagiri.log 2>&1 &) && for i in \$(seq 30); do [ -S /run/asagiri/docker.sock ] && exit 0; sleep 1; done; cat /var/log/asagiri.log; exit 1"
  step "$c" "socket owned by group asagiri, mode 660" "stat -c '%G %a' /run/asagiri/docker.sock | grep -q '^asagiri 660'"
  local cli
  if [ "$full" = 1 ]; then
    step "$c" "/usr/bin/docker is Asagiri's, through update-alternatives" "readlink -f /usr/bin/docker | grep -q /usr/libexec/asagiri/docker"
    step "$c" "docker version, no DOCKER_HOST needed" "for i in \$(seq 30); do docker version >/dev/null 2>&1 && break; sleep 1; done; docker version --format '{{.Server.Os}}' | grep -q linux"
    step "$c" "docker compose and buildx plugins found" "docker compose version | grep -q 'v5' && docker buildx version | grep -q 'v0.38'"
    step "$c" "DOCKER_HOST set by the user wins over Asagiri's default" "DOCKER_HOST=unix:///nonexistent docker version 2>&1 | grep -q nonexistent"
    cli=docker
  elif [ -n "$clidir" ]; then
    step "$c" "docker version through the socket" "for i in \$(seq 30); do /opt/docker/docker -H unix:///run/asagiri/docker.sock version >/dev/null 2>&1 && break; sleep 1; done; /opt/docker/docker -H unix:///run/asagiri/docker.sock version --format '{{.Server.Os}}' | grep -q linux"
    cli="/opt/docker/docker -H unix:///run/asagiri/docker.sock"
  fi
  if [ -n "${cli:-}" ]; then
    if [ -n "${ASAGIRI_EXPECTED_VERSION:-}" ]; then
      # Docker's Version is a compatibility version. The Engine component
      # preserves AsagiriVersion even when the CLI drops unknown root fields.
      step "$c" "packaged engine reports release version $ASAGIRI_EXPECTED_VERSION" "$cli version --format '{{index (index .Server.Components 0).Details \"AsagiriVersion\"}}' | grep -Fx '$ASAGIRI_EXPECTED_VERSION'"
    fi
    local alpine=alpine:3.21
    if [ -n "${ASAGIRI_CI_PERF_IMAGE:-}" ]; then
      # CI already verified this platform's pinned Alpine image in the outer engine.
      alpine=$ASAGIRI_CI_PERF_IMAGE
      if [[ ! $alpine =~ ^sha256:[a-f0-9]{64}$ ]]; then bad "invalid Alpine image ID"; return; fi
      if [ ! -f "$tmp/alpine.tar" ]; then
        if ! $docker image save -o "$tmp/alpine.part" "$alpine" || ! mv "$tmp/alpine.part" "$tmp/alpine.tar"; then
          bad "save cached Alpine image"
          return
        fi
      fi
      $docker cp "$tmp/alpine.tar" "$c:/asagiri-package-alpine.tar" || { bad "copy cached Alpine image"; return; }
      step "$c" "load cached Alpine into the packaged engine" "$cli load -i /asagiri-package-alpine.tar"
    fi
    step "$c" "docker run alpine on the packaged engine" "timeout -s KILL 120 $cli run --rm $alpine cat /etc/alpine-release | grep -q '^3\.'"
    # The Linux guest starts lazily; /version alone does not create its data.
    step "$c" "/var/lib/asagiri is 710, not world-readable" "test \"\$(stat -c %a /var/lib/asagiri)\" = 710"
  else
    echo "  [skip] docker run (pass a static docker CLI dir as the 3rd argument)"
  fi
  step "$c" "dpkg -r removes binaries, keeps data" "dpkg -r $name && test ! -e /usr/bin/asagiri -a ! -e /lib/systemd/system/asagiri.service && test -d /var/lib/asagiri-daemon"
  [ "$full" = 1 ] && step "$c" "docker alternative withdrawn" "test ! -e /usr/bin/docker"
  step "$c" "dpkg -P drops data and group" "dpkg -P $name && test ! -e /var/lib/asagiri -a ! -e /var/lib/asagiri-daemon && ! getent group asagiri"
  $docker rm -fv "$c" >/dev/null 2>&1

  # Every .deb now depends on libc6 (the GNU engine), so the check is for the
  # package that carries the window, whose glibc floor this guards.
  if [ "$full" = 1 ] && dpkg-deb -c "$deb" | grep -q usr/lib/asagiri/asagiri-window; then
    # Ubuntu 22.04 ships glibc 2.35; the .deb must install there (#252), and
    # --no-install-recommends must install cleanly without GTK/WebKitGTK (#260).
    echo "== .deb installs on Ubuntu 22.04 (glibc 2.35, --no-install-recommends)"
    local c22=asagiri-deb22-test-$name-$$ debname22
    containers+=("$c22")
    debname22=$(basename "$deb")
    $docker rm -f "$c22" >/dev/null 2>&1
    $docker run -d --name "$c22" --privileged --tmpfs /run --tmpfs /tmp -v "$out:/pkg:ro" ubuntu:22.04 sleep infinity >/dev/null
    step "$c22" "apt installs the .deb on 22.04 without Recommends" "apt-get update -qq >/dev/null 2>&1 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends /pkg/$debname22"
    step "$c22" "window binary meets glibc 2.35 floor" "ldd /usr/lib/asagiri/asagiri-window >/dev/null 2>&1 && ! ldd /usr/lib/asagiri/asagiri-window 2>&1 | grep -q 'GLIBC_'"
    step "$c22" "asagiri ui explains missing GTK and WebKitGTK libraries" "! /usr/bin/asagiri ui >/dev/null 2>&1 && /usr/bin/asagiri ui 2>&1 | grep -q 'WebKitGTK 4.1 (missing:'"
    step "$c22" "dpkg -r removes the package" "dpkg -r $name && test ! -e /usr/bin/asagiri"
    $docker rm -f "$c22" >/dev/null 2>&1
  fi

  echo "== .rpm in a Fedora container"
  local rpmname; rpmname=$(basename "$rpm")
  $docker run --rm -v "$out:/pkg:ro" "${ASAGIRI_CI_RPM_IMAGE:-fedora:41}" bash -c "
    dnf -y install /pkg/$rpmname >/tmp/i.log 2>&1 || { cat /tmp/i.log; exit 1; }
    test -x /usr/bin/asagiri && test -x /usr/bin/asagiri-init && test -f /usr/lib/systemd/system/asagiri.service && test -f /usr/share/licenses/$name/LICENSE || exit 2
    getent group asagiri >/dev/null || exit 3
    rpm -q $name >/dev/null || exit 4
    rpm -V $name || exit 7
    test -s /etc/pki/tls/certs/ca-bundle.crt || exit 10
    if [ $full = 1 ]; then readlink -f /usr/bin/docker | grep -q /usr/libexec/asagiri/docker || exit 8; docker --version | grep -q 'version 29' || exit 9; fi
    rpm -e $name >/tmp/e.log 2>&1 || { cat /tmp/e.log; exit 5; }
    test ! -e /usr/bin/asagiri && test ! -e /usr/lib/systemd/system/asagiri.service && test ! -e /usr/bin/docker || exit 6
    echo RPM-OK" >"$tmp/rpm-test.log" 2>&1
  local code=$?
  check "dnf install lays files, group, verifies$([ "$full" = 1 ] && echo ', docker on PATH'), rpm -e removes cleanly (exit $code)" "test $code -eq 0 && grep -q RPM-OK '$tmp/rpm-test.log'"
  [ $code -ne 0 ] && sed 's/^/         /' "$tmp/rpm-test.log" | tail -5
}

test_package asagiri-lite 0
ls "$out"/asagiri_*.deb >/dev/null 2>&1 && test_package asagiri 1
echo
echo "== $fail failed"
exit $fail
