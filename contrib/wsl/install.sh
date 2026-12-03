#!/bin/sh
# Asagiri on Windows: run inside a WSL2 distro, as root, from the directory that
# holds the Linux build (cargo xtask windows; x86-64, or arm64 with --arch arm64):
#   wsl -d Ubuntu -u root sh ./install.sh [--with-docker-cli]
# Containers run on WSL2's Linux kernel. The daemon serves its unix socket
# only; asagiri-win.exe carries the Windows docker CLI's connections to it over
# `asagiri bridge` (see ../windows/asagiri.ps1). It is not served on TCP: WSL's
# localhost relay drops half-closes, which `docker run` needs.
set -eu

usage="usage: sh ./install.sh [--with-docker-cli]"
with_cli=0
[ "${ASAGIRI_INSTALL_DOCKER_CLI:-}" = 1 ] && with_cli=1
for arg in "$@"; do
  case "$arg" in
    --with-docker-cli) with_cli=1 ;;
    -h|--help|help) echo "$usage"; exit 0 ;;
    *) echo "$usage" >&2; exit 2 ;;
  esac
done

root=${ASAGIRI_INSTALL_ROOT:-}
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$root/usr/local/bin"
install -m 755 "$here/asagiri" "$here/asagiri-init" "$root/usr/local/bin/"
if [ -x "$here/asagiri-forge" ]; then
  install -m 755 "$here/asagiri-forge" "$root/usr/local/bin/"
elif [ ! -e "$root/usr/local/bin/asagiri-forge" ] && [ ! -L "$root/usr/local/bin/asagiri-forge" ]; then
  ln -s asagiri "$root/usr/local/bin/asagiri-forge"
fi
if [ ! -e "$root/usr/local/bin/kfg" ] && [ ! -L "$root/usr/local/bin/kfg" ]; then
  ln -s asagiri-forge "$root/usr/local/bin/kfg"
fi

has_group() {
  if [ -n "$root" ]; then
    grep -q "^$1:" "$root/etc/group" 2>/dev/null
  elif command -v getent >/dev/null 2>&1; then
    getent group "$1" >/dev/null 2>&1
  else
    grep -q "^$1:" /etc/group 2>/dev/null
  fi
}

sock_group=""
if has_group docker; then
  sock_group=docker
else
  if [ -z "$root" ] && ! has_group asagiri; then
    groupadd --system asagiri 2>/dev/null || addgroup -S asagiri 2>/dev/null || true
  fi
  if has_group asagiri; then
    sock_group=asagiri
  fi
fi

if [ -d "${ASAGIRI_SYSTEMD_DIR:-$root/run/systemd/system}" ]; then
  mkdir -p "$root/etc/systemd/system"
  {
    cat <<'UNIT'
[Unit]
Description=Asagiri container engine
Documentation=https://runkiri.com
After=network-online.target docker.service
Wants=network-online.target

[Service]
ExecStart=/usr/local/bin/asagiri daemon
Environment=ASAGIRI_SOCKET=/run/asagiri/docker.sock
UNIT
    [ -n "$sock_group" ] && printf 'Environment=ASAGIRI_SOCKET_GROUP=%s\n' "$sock_group"
    cat <<'UNIT'
Environment=HOME=/var/lib/asagiri-daemon
Delegate=yes
LimitNPROC=infinity
LimitCORE=infinity
TasksMax=infinity
KillMode=mixed
Restart=on-failure
ExecStartPost=-/bin/sh -c '[ -e /etc/asagiri/no-docker-sock ] || [ "$$(readlink /run/docker.sock)" = /run/asagiri/docker.sock ] || [ -e /run/docker.sock ] || [ -L /run/docker.sock ] || ln -s /run/asagiri/docker.sock /run/docker.sock'
ExecStopPost=-/bin/sh -c '[ "$$(readlink /run/docker.sock)" != /run/asagiri/docker.sock ] || rm -f /run/docker.sock'
RuntimeDirectory=asagiri
RuntimeDirectoryMode=0755
StateDirectory=asagiri-daemon
StateDirectoryMode=0700
UMask=0027

[Install]
WantedBy=multi-user.target
UNIT
  } > "$root/etc/systemd/system/asagiri.service"
  chmod 644 "$root/etc/systemd/system/asagiri.service"
  systemctl daemon-reload
  systemctl enable asagiri
  systemctl restart asagiri
else
  # No systemd in this distro: start Asagiri when WSL boots it.
  mkdir -p "$root/run/asagiri" "$root/var/lib/asagiri-daemon" "$root/etc"
  chmod 755 "$root/run/asagiri"
  chmod 700 "$root/var/lib/asagiri-daemon"
  if ! grep -q 'asagiri daemon' "$root/etc/wsl.conf" 2>/dev/null; then
    printf '\n[boot]\ncommand = HOME=/var/lib/asagiri-daemon nohup /usr/local/bin/asagiri daemon >/var/log/asagiri.log 2>&1 &\n' >> "$root/etc/wsl.conf"
  fi
  if [ -z "$root" ]; then
    pkill -f '/usr/local/bin/asagiri daemon' 2>/dev/null || true
    HOME=/var/lib/asagiri-daemon nohup /usr/local/bin/asagiri daemon >/var/log/asagiri.log 2>&1 &
  fi
fi

if [ "$with_cli" = 1 ]; then
  if [ -n "$root" ]; then
    HOME="${HOME:-/var/lib/asagiri-daemon}" "$root/usr/local/bin/asagiri" install-cli --if-missing --root "$root"
  else
    HOME=/var/lib/asagiri-daemon /usr/local/bin/asagiri install-cli --if-missing
  fi
fi

echo "Asagiri runs in WSL on /run/asagiri/docker.sock"
