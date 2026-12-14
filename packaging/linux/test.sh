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
trap 'rm -rf "$tmp"' EXIT
ok() { echo "  [ok]   $1"; }
bad() { echo "  [FAIL] $1"; fail=$((fail + 1)); }
check() { if eval "$2" >/dev/null 2>&1; then ok "$1"; else bad "$1"; fi; }
step() { # container name command
  if $docker exec "$1" bash -c "$3" >"$tmp/step.log" 2>&1; then ok "$2"; else bad "$2"; sed 's/^/         /' "$tmp/step.log" | tail -5; fi
}

test_package() { # name full(0|1)
  local name=$1 full=$2
  local deb rpm; deb=$(ls "$out"/${name}_*.deb) rpm=$(ls "$out"/${name}-[0-9]*.rpm)
  echo
  echo "#### $name"
  echo "== packages"
  dpkg-deb -I "$deb" | sed -n '2,9p' | sed 's/^/     /'
  check "deb lists asagiri, asagiri-init, asagiri-forge, kfg, unit, copyright" "dpkg-deb -c '$deb' | grep -q 'usr/bin/asagiri$' && dpkg-deb -c '$deb' | grep -q usr/bin/asagiri-init && dpkg-deb -c '$deb' | grep -q usr/bin/asagiri-forge && dpkg-deb -c '$deb' | grep -q usr/bin/kfg && dpkg-deb -c '$deb' | grep -q lib/systemd/system/asagiri.service && dpkg-deb -c '$deb' | grep -q usr/share/doc/$name/copyright"
  check "deb carries LICENSE and NOTICE" "dpkg-deb -c '$deb' | grep -q usr/share/doc/$name/LICENSE && dpkg-deb -c '$deb' | grep -q usr/share/doc/$name/NOTICE"
  if [ "$full" = 1 ]; then
    check "deb carries docker, compose, buildx" "dpkg-deb -c '$deb' | grep -q usr/libexec/asagiri/bin/docker && dpkg-deb -c '$deb' | grep -q usr/libexec/asagiri/cli-plugins/docker-compose && dpkg-deb -c '$deb' | grep -q usr/libexec/asagiri/cli-plugins/docker-buildx && ! dpkg-deb -c '$deb' | grep -q usr/lib/docker/"
  else
    check "deb carries no docker CLI" "! dpkg-deb -c '$deb' | grep -q libexec/asagiri"
  fi
  check "deb carries no GUI window or launcher" "! dpkg-deb -c '$deb' | grep -E -q 'usr/lib/asagiri/asagiri-window$|asagiri\.desktop$'"
  check "deb has no libc6, GTK, WebKitGTK, or polkit dependencies" "! dpkg-deb -f '$deb' Depends | grep -E -q 'libc6|gtk|webkit2gtk|pkexec|policykit' && ! dpkg-deb -f '$deb' Recommends | grep -E -q 'gtk|webkit2gtk|pkexec|policykit' && dpkg-deb -f '$deb' Recommends | grep -q 'apparmor' && dpkg-deb -f '$deb' Suggests | grep -q 'asagiri-ui'"
  check "deb maintainer scripts" "rm -rf '$tmp/deb-ctl' && dpkg-deb -e '$deb' '$tmp/deb-ctl' && test -x '$tmp/deb-ctl/postinst' -a -x '$tmp/deb-ctl/prerm' -a -x '$tmp/deb-ctl/postrm'"
  rpm -qpi "$rpm" 2>/dev/null | grep -E '^(Name|Version|Release|Architecture|License|Size|Summary)' | sed 's/^/     /'
  check "rpm lists asagiri, asagiri-init, asagiri-forge, kfg, unit, licences" "rpm -qpl '$rpm' | grep -q '^/usr/bin/asagiri$' && rpm -qpl '$rpm' | grep -q /usr/bin/asagiri-init && rpm -qpl '$rpm' | grep -q /usr/bin/asagiri-forge && rpm -qpl '$rpm' | grep -q /usr/bin/kfg && rpm -qpl '$rpm' | grep -q /usr/lib/systemd/system/asagiri.service && rpm -qpl '$rpm' | grep -q LICENSE && rpm -qpl '$rpm' | grep -q NOTICE"
  check "rpm carries no GUI window or launcher" "! rpm -qpl '$rpm' | grep -E -q 'asagiri-window$|asagiri\.desktop$'"
  check "rpm needs nothing beyond rpmlib, shadow-utils, /bin/sh, update-alternatives" "! rpm -qp --requires '$rpm' | grep -v -E '^(rpmlib|shadow-utils|/bin/sh|/usr/sbin/update-alternatives|rtld)'"
  check "rpm has no GTK, WebKitGTK, or polkit dependencies and provides asagiri-engine" "! rpm -qp --requires '$rpm' | grep -E -q 'gtk|webkit2gtk|polkit' && ! rpm -qp --recommends '$rpm' | grep -E -q 'gtk|webkit2gtk|polkit' && rpm -qp --provides '$rpm' | grep -q 'asagiri-engine' && rpm -qp --suggests '$rpm' | grep -qx 'asagiri-ui'"
  check "rpm scripts: pre, post, preun, postun" "rpm -qp --scripts '$rpm' | grep -q preinstall && rpm -qp --scripts '$rpm' | grep -q postinstall && rpm -qp --scripts '$rpm' | grep -q preuninstall && rpm -qp --scripts '$rpm' | grep -q postuninstall"

  echo "== .deb in a privileged Ubuntu container"
  local c=asagiri-deb-test-$name debname; debname=$(basename "$deb")
  local climount=()
  [ -n "$clidir" ] && climount=(-v "$(cd "$clidir" && pwd):/opt/docker:ro")
  $docker rm -f "$c" >/dev/null 2>&1
  $docker run -d --name "$c" --privileged --tmpfs /run --tmpfs /tmp -v "$out:/pkg:ro" "${climount[@]}" ubuntu:24.04 sleep infinity >/dev/null
  step "$c" "dpkg -i" "dpkg -i /pkg/$debname"
  step "$c" "/usr/bin/asagiri, asagiri-init, unit, copyright" "test -x /usr/bin/asagiri -a -x /usr/bin/asagiri-init -a -f /lib/systemd/system/asagiri.service -a -f /usr/share/doc/$name/copyright"
  step "$c" "group asagiri made by postinst" "getent group asagiri"
  step "$c" "engine starts as the unit would" "mkdir -p /run/asagiri /var/lib/asagiri-daemon && chmod 755 /run/asagiri && (ASAGIRI_SOCKET=/run/asagiri/docker.sock ASAGIRI_SOCKET_GROUP=asagiri HOME=/var/lib/asagiri-daemon nohup /usr/bin/asagiri daemon >/var/log/asagiri.log 2>&1 &) && for i in \$(seq 30); do [ -S /run/asagiri/docker.sock ] && exit 0; sleep 1; done; cat /var/log/asagiri.log; exit 1"
  step "$c" "socket owned by group asagiri, mode 660" "stat -c '%G %a' /run/asagiri/docker.sock | grep -q '^asagiri 660'"
  step "$c" "/var/lib/asagiri is 710, not world-readable" "test \"\$(stat -c %a /var/lib/asagiri)\" = 710"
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
    # Nested in a container, overlay on overlay: the engine may answer the API
    # yet not run a container. test-host.sh proves that on a real host.
    step "$c" "docker run alpine on the packaged engine (nested; may be denied by the host)" "timeout -s KILL 120 $cli run --rm alpine cat /etc/alpine-release | grep -q '^3\.'"
  else
    echo "  [skip] docker run (pass a static docker CLI dir as the 3rd argument)"
  fi
  step "$c" "dpkg -r removes binaries, keeps data" "dpkg -r $name && test ! -e /usr/bin/asagiri -a ! -e /lib/systemd/system/asagiri.service && test -d /var/lib/asagiri-daemon"
  [ "$full" = 1 ] && step "$c" "docker alternative withdrawn" "test ! -e /usr/bin/docker"
  step "$c" "dpkg -P drops data and group" "dpkg -P $name && test ! -e /var/lib/asagiri -a ! -e /var/lib/asagiri-daemon && ! getent group asagiri"
  $docker rm -f "$c" >/dev/null 2>&1

  if [ "$full" = 1 ]; then
    # Default apt install on Ubuntu 22.04 must stay headless without GUI packages
    # (#532), and asagiri ui must guide users to install asagiri-ui.
    echo "== .deb installs headless on Ubuntu 22.04 (without GUI deps)"
    local c22=asagiri-deb22-test-$name debname22
    debname22=$(basename "$deb")
    $docker rm -f "$c22" >/dev/null 2>&1
    $docker run -d --name "$c22" --privileged --tmpfs /run --tmpfs /tmp -v "$out:/pkg:ro" ubuntu:22.04 sleep infinity >/dev/null
    step "$c22" "apt installs asagiri cleanly without GUI packages" "apt-get update -qq >/dev/null 2>&1 && DEBIAN_FRONTEND=noninteractive apt-get install -y /pkg/$debname22 && ! dpkg -s libgtk-3-0 >/dev/null 2>&1 && ! dpkg -s libwebkit2gtk-4.1-0 >/dev/null 2>&1"
    step "$c22" "asagiri ui explains how to install asagiri-ui" "! /usr/bin/asagiri ui >/dev/null 2>&1 && /usr/bin/asagiri ui 2>&1 | grep -q 'asagiri-ui'"
    step "$c22" "dpkg -r removes the package" "dpkg -r $name && test ! -e /usr/bin/asagiri"
    $docker rm -f "$c22" >/dev/null 2>&1
  fi

  echo "== .rpm in a Fedora container"
  local rpmname; rpmname=$(basename "$rpm")
  $docker run --rm -v "$out:/pkg:ro" fedora:41 bash -c "
    rpm -ivh /pkg/$rpmname >/tmp/i.log 2>&1 || { cat /tmp/i.log; exit 1; }
    test -x /usr/bin/asagiri && test -x /usr/bin/asagiri-init && test -f /usr/lib/systemd/system/asagiri.service && test -f /usr/share/licenses/$name/LICENSE || exit 2
    getent group asagiri >/dev/null || exit 3
    rpm -q $name >/dev/null || exit 4
    rpm -V $name || exit 7
    if [ $full = 1 ]; then readlink -f /usr/bin/docker | grep -q /usr/libexec/asagiri/docker || exit 8; docker --version | grep -q 'version 29' || exit 9; fi
    rpm -e $name >/tmp/e.log 2>&1 || { cat /tmp/e.log; exit 5; }
    test ! -e /usr/bin/asagiri && test ! -e /usr/lib/systemd/system/asagiri.service && test ! -e /usr/bin/docker || exit 6
    echo RPM-OK" >"$tmp/rpm-test.log" 2>&1
  local code=$?
  check "rpm -ivh lays files, group, verifies$([ "$full" = 1 ] && echo ', docker on PATH'), rpm -e removes cleanly (exit $code)" "test $code -eq 0 && grep -q RPM-OK '$tmp/rpm-test.log'"
  [ $code -ne 0 ] && sed 's/^/         /' "$tmp/rpm-test.log" | tail -5
}

test_ui_package() {
  local deb rpm base_deb base_rpm
  deb=$(ls "$out"/asagiri-ui_*.deb) rpm=$(ls "$out"/asagiri-ui-[0-9]*.rpm)
  base_deb=$(ls "$out"/asagiri_*.deb) base_rpm=$(ls "$out"/asagiri-[0-9]*.rpm)
  echo
  echo "#### asagiri-ui"
  echo "== packages"
  dpkg-deb -I "$deb" | sed -n '2,9p' | sed 's/^/     /'
  check "deb lists asagiri-window, desktop, icons, metainfo, copyright" "dpkg-deb -c '$deb' | grep -q 'usr/lib/asagiri/asagiri-window$' && dpkg-deb -c '$deb' | grep -q 'usr/share/applications/asagiri.desktop$' && dpkg-deb -c '$deb' | grep -q 'usr/share/icons/hicolor/scalable/apps/asagiri.svg$' && dpkg-deb -c '$deb' | grep -q 'usr/share/metainfo/dev.asagiri.Asagiri.metainfo.xml$' && dpkg-deb -c '$deb' | grep -q 'usr/share/doc/asagiri-ui/copyright$'"
  check "deb declares asagiri/asagiri-lite, libc6, GTK 3, WebKitGTK 4.1, and Breaks/Replaces" "dpkg-deb -f '$deb' Depends | grep -q 'asagiri (=' && dpkg-deb -f '$deb' Depends | grep -q 'asagiri-lite (=' && dpkg-deb -f '$deb' Depends | grep -q 'libc6 (>=' && dpkg-deb -f '$deb' Depends | grep -q 'libgtk-3-0' && dpkg-deb -f '$deb' Depends | grep -q 'libwebkit2gtk-4.1-0' && dpkg-deb -f '$deb' Recommends | grep -q 'pkexec' && dpkg-deb -f '$deb' Breaks | grep -q 'asagiri (<<' && dpkg-deb -f '$deb' Replaces | grep -q 'asagiri (<<'"
  check "deb prerm script" "rm -rf '$tmp/deb-ui-ctl' && dpkg-deb -e '$deb' '$tmp/deb-ui-ctl' && test -x '$tmp/deb-ui-ctl/prerm'"
  rpm -qpi "$rpm" 2>/dev/null | grep -E '^(Name|Version|Release|Architecture|License|Size|Summary)' | sed 's/^/     /'
  check "rpm lists asagiri-window, desktop, icons, metainfo, licences" "rpm -qpl '$rpm' | grep -q '^/usr/lib/asagiri/asagiri-window$' && rpm -qpl '$rpm' | grep -q '/usr/share/applications/asagiri.desktop$' && rpm -qpl '$rpm' | grep -q '/usr/share/icons/hicolor/scalable/apps/asagiri.svg$' && rpm -qpl '$rpm' | grep -q '/usr/share/metainfo/dev.asagiri.Asagiri.metainfo.xml$' && rpm -qpl '$rpm' | grep -q LICENSE && rpm -qpl '$rpm' | grep -q NOTICE"
  check "rpm requires asagiri-engine, gtk3, webkit2gtk4.1 and conflicts older asagiri" "rpm -qp --requires '$rpm' | grep -q 'asagiri-engine =' && rpm -qp --requires '$rpm' | grep -qx 'gtk3' && rpm -qp --requires '$rpm' | grep -qx 'webkit2gtk4.1' && rpm -qp --recommends '$rpm' | grep -qx 'polkit' && rpm -qp --conflicts '$rpm' | grep -q 'asagiri <'"
  check "rpm preun script" "rpm -qp --scripts '$rpm' | grep -q preuninstall"

  echo "== asagiri-ui .deb glibc floor and missing-libs check on Ubuntu 22.04"
  local cui=asagiri-deb22-test-ui uidebname basedebname
  uidebname=$(basename "$deb")
  basedebname=$(basename "$base_deb")
  $docker rm -f "$cui" >/dev/null 2>&1
  $docker run -d --name "$cui" --privileged --tmpfs /run --tmpfs /tmp -v "$out:/pkg:ro" ubuntu:22.04 sleep infinity >/dev/null
  step "$cui" "dpkg installs asagiri then asagiri-ui (--force-depends without GTK)" "dpkg -i /pkg/$basedebname && dpkg --force-depends -i /pkg/$uidebname"
  step "$cui" "window binary meets glibc 2.35 floor" "ldd /usr/lib/asagiri/asagiri-window >/dev/null 2>&1 && ! ldd /usr/lib/asagiri/asagiri-window 2>&1 | grep -q 'GLIBC_'"
  step "$cui" "asagiri ui explains missing GTK and WebKitGTK libraries" "! /usr/bin/asagiri ui >/dev/null 2>&1 && /usr/bin/asagiri ui 2>&1 | grep -q 'WebKitGTK 4.1 (missing:'"
  step "$cui" "dpkg -r asagiri-ui removes window while keeping asagiri" "dpkg -r asagiri-ui && test ! -e /usr/lib/asagiri/asagiri-window -a -x /usr/bin/asagiri && dpkg -r asagiri"
  $docker rm -f "$cui" >/dev/null 2>&1

  echo "== asagiri-ui .rpm in a Fedora container"
  local uirpmname baserpmname
  uirpmname=$(basename "$rpm")
  baserpmname=$(basename "$base_rpm")
  $docker run --rm -v "$out:/pkg:ro" fedora:41 bash -c "
    rpm -ivh /pkg/$baserpmname >/tmp/ib.log 2>&1 || { cat /tmp/ib.log; exit 1; }
    rpm -ivh --nodeps /pkg/$uirpmname >/tmp/iu.log 2>&1 || { cat /tmp/iu.log; exit 2; }
    test -x /usr/lib/asagiri/asagiri-window && test -f /usr/share/applications/asagiri.desktop && test -f /usr/share/licenses/asagiri-ui/LICENSE || exit 3
    rpm -V asagiri-ui || exit 4
    rpm -e asagiri-ui >/tmp/eu.log 2>&1 || { cat /tmp/eu.log; exit 5; }
    test ! -e /usr/lib/asagiri/asagiri-window && test -x /usr/bin/asagiri || exit 6
    rpm -e asagiri >/tmp/eb.log 2>&1 || { cat /tmp/eb.log; exit 7; }
    echo RPM-UI-OK" >"$tmp/rpm-ui-test.log" 2>&1
  local code=$?
  check "rpm -ivh asagiri-ui lays window and launcher, verifies, rpm -e keeps asagiri (exit $code)" "test $code -eq 0 && grep -q RPM-UI-OK '$tmp/rpm-ui-test.log'"
  [ $code -ne 0 ] && sed 's/^/         /' "$tmp/rpm-ui-test.log" | tail -5
}

test_appimage() {
  local appimage zsync appname clicheck=""
  for appimage in "$out"/Asagiri-*.AppImage; do break; done
  zsync="${appimage}.zsync"
  appname=$(basename "$appimage")
  echo "== AppImage ($appname)"
  check ".zsync exists next to $appname" "test -x '$appimage' && test -s '$zsync'"
  [ -n "${clidir:-}" ] && clicheck="test -x squashfs-root/usr/libexec/asagiri/bin/docker && test -x squashfs-root/usr/libexec/asagiri/docker && test -x squashfs-root/usr/libexec/asagiri/cli-plugins/docker-compose && test -x squashfs-root/usr/libexec/asagiri/cli-plugins/docker-buildx || exit 6"
  $docker run --rm -v "$out:/pkg:ro" ubuntu:24.04 bash -c "
    set -e
    arch=\$(uname -m)
    case '/pkg/$appname' in
      *-\$arch.AppImage) ;;
      *) echo APPIMAGE-SKIP; exit 0 ;;
    esac
    '/pkg/$appname' --appimage-updateinformation | grep -q '^gh-releases-zsync|libracoder|asagiri|latest|Asagiri-\*-'\"\$arch\"'\.AppImage\.zsync\$' || exit 2
    APPIMAGE_EXTRACT_AND_RUN=1 '/pkg/$appname' --version | grep -qi asagiri || exit 3
    mkdir -p /tmp/app && cd /tmp/app && '/pkg/$appname' --appimage-extract >/dev/null || exit 4
    test -x squashfs-root/AppRun && test -x squashfs-root/usr/bin/asagiri && test -x squashfs-root/usr/bin/asagiri-init && test -x squashfs-root/usr/bin/asagiri-window || exit 5
    test -L squashfs-root/usr/bin/asagiri-forge || test -x squashfs-root/usr/bin/asagiri-forge || exit 5
    test -L squashfs-root/usr/bin/kfg && test -f squashfs-root/asagiri.desktop && test -f squashfs-root/usr/share/applications/asagiri.desktop || exit 5
    test -f squashfs-root/asagiri.png && readlink squashfs-root/.DirIcon | grep -qx asagiri.png && test -f squashfs-root/.DirIcon || exit 5
    for s in 16 32 64 128 256 512; do test -f squashfs-root/usr/share/icons/hicolor/\${s}x\${s}/apps/asagiri.png || exit 5; done
    test -f squashfs-root/usr/share/icons/hicolor/scalable/apps/asagiri.svg || exit 5
    test -f squashfs-root/usr/share/metainfo/dev.asagiri.Asagiri.metainfo.xml && test -f squashfs-root/usr/share/doc/asagiri/LICENSE && test -f squashfs-root/usr/share/doc/asagiri/NOTICE || exit 5
    grep -q '^X-AppImage-UpdateInformation=gh-releases-zsync|libracoder|asagiri|latest|Asagiri-\*-'\"\$arch\"'\.AppImage\.zsync\$' squashfs-root/asagiri.desktop || exit 5
    $clicheck
    echo APPIMAGE-OK" >"$tmp/appimage-test.log" 2>&1
  local code=$?
  check "AppImage extracts, reports zsync info, runs --version (exit $code)" "test $code -eq 0 && grep -qE 'APPIMAGE-(OK|SKIP)' '$tmp/appimage-test.log'"
  [ $code -ne 0 ] && sed 's/^/         /' "$tmp/appimage-test.log" | tail -10
}

test_package asagiri-lite 0
ls "$out"/asagiri_*.deb >/dev/null 2>&1 && test_package asagiri 1
ls "$out"/asagiri-ui_*.deb >/dev/null 2>&1 && test_ui_package
ls "$out"/Asagiri-*.AppImage >/dev/null 2>&1 && test_appimage
echo
echo "== $fail failed"
exit $fail
