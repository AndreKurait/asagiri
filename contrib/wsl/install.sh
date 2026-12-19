#!/bin/sh
# Asagiri on Windows: run inside a WSL2 distro, as root, from the directory that
# holds the Linux build (cargo xtask windows; x86-64, or arm64 with --arch arm64):
#   wsl -d Ubuntu -u root sh ./install.sh [--with-docker-cli]
# Containers run on WSL2's Linux kernel. The daemon serves its unix socket
# only; asagiri-win.exe carries the Windows docker CLI's connections to it over
# `asagiri bridge` (see ../windows/asagiri.ps1). It is not served on TCP: WSL's
# localhost relay drops half-closes, which `docker run` needs.
set -eu
boot_entry() {
  printf '\n[boot]\ncommand = HOME=/var/lib/asagiri-daemon ASAGIRI_SOCKET=/var/lib/asagiri-daemon/.asagiri/run/docker.sock nohup /usr/local/bin/asagiri daemon >/var/log/asagiri.log 2>&1 &\n'
}

# Address only the command in a boot section. Other WSL sections may also
# contain command keys. Keep the original command text for uninstall.
boot_command_line() {
  awk '
    /^[[:space:]]*\[/ { boot = (tolower($0) ~ /^[[:space:]]*\[boot\][[:space:]]*$/) }
    boot && tolower($0) ~ /^[[:space:]]*command[[:space:]]*=/ { print NR; exit }
  ' "$1"
}
helper_contents() {
  cat <<'START'
#!/bin/sh
export HOME=/var/lib/asagiri-daemon ASAGIRI_SOCKET=/var/lib/asagiri-daemon/.asagiri/run/docker.sock
nohup /usr/local/bin/asagiri daemon </dev/null >/var/log/asagiri.log 2>&1 &
START
}
start_helper=/usr/local/bin/asagiri-wsl-start
managed_helper() {
  helper=${1:-$start_helper}
  [ ! -L "$helper" ] && [ -f "$helper" ] && helper_contents | cmp -s - "$helper"
}
remove_legacy_entry() (
  conf=$1
  suffix=$(mktemp)
  trap 'rm -f "$suffix"' EXIT
  boot_entry > "$suffix"
  bytes=$(wc -c < "$suffix")
  if tail -c "$bytes" "$conf" | cmp -s - "$suffix"; then
    total=$(wc -c < "$conf")
    truncate -s "$((total - bytes))" "$conf"
  else
    # Later settings may belong to this boot section. Keep the section and
    # remove only our exact command immediately beneath its generated header.
    command=$(tail -n 1 "$suffix")
    offset=$(LC_ALL=C awk -v command="$command" '
      previous == "[boot]" && $0 == command { print bytes; exit }
      { previous = $0; bytes += length($0) + 1 }
    ' "$conf")
    if [ -n "$offset" ]; then
      conf=$(readlink -f "$conf")
      updated=$(mktemp "${conf}.XXXXXX")
      trap 'rm -f "$suffix" "$updated"' EXIT
      cp -p "$conf" "$updated"
      {
        head -c "$offset" "$conf"
        tail -c "+$((offset + ${#command} + 2))" "$conf"
      } > "$updated"
      mv -f "$updated" "$conf"
    fi
  fi
)
if [ "${1:-}" = --remove-boot-entry ]; then
  conf=/etc/wsl.conf
  [ -f "$conf" ] || exit 0
  conf=$(readlink -f "$conf")
  line=$(boot_command_line "$conf")
  if [ -n "$line" ] && sed -n "${line}p" "$conf" | grep -Fq "=$start_helper; "; then
    sed -i "${line}s|=$start_helper; |=|" "$conf"
    if managed_helper; then rm -f "$start_helper"; fi
  fi
  remove_legacy_entry "$conf"
  exit 0
fi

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
if [ -z "$root" ] && ! has_group asagiri; then
  groupadd --system asagiri 2>/dev/null || addgroup -S asagiri 2>/dev/null || true
fi
if has_group asagiri; then
  sock_group=asagiri
fi

if [ -d "${ASAGIRI_SYSTEMD_DIR:-$root/run/systemd/system}" ]; then
  mkdir -p "$root/etc/systemd/system"
  {
    cat <<'UNIT'
[Unit]
Description=Asagiri container engine
Documentation=https://andrekurait.github.io/asagiri
After=network-online.target docker.service
Wants=network-online.target

[Service]
ExecStart=/usr/local/bin/asagiri daemon
Environment=ASAGIRI_SOCKET=/var/lib/asagiri-daemon/.asagiri/run/docker.sock
UNIT
    [ -n "$sock_group" ] && printf 'Environment=ASAGIRI_SOCKET_GROUP=%s\n' "$sock_group"
    cat <<'UNIT'
Environment=HOME=/var/lib/asagiri-daemon
Delegate=yes
LimitNPROC=infinity
LimitCORE=infinity
# Container threads share this unit's budget; use per-container PID limits.
TasksMax=infinity
KillMode=mixed
Restart=on-failure
ExecStartPost=-/bin/sh -c '[ -e /etc/asagiri/no-docker-sock ] || [ "$$(readlink /run/docker.sock)" = /var/lib/asagiri-daemon/.asagiri/run/docker.sock ] || [ -e /run/docker.sock ] || [ -L /run/docker.sock ] || ln -s /var/lib/asagiri-daemon/.asagiri/run/docker.sock /run/docker.sock'
ExecStopPost=-/bin/sh -c '[ "$$(readlink /run/docker.sock)" != /var/lib/asagiri-daemon/.asagiri/run/docker.sock ] || rm -f /run/docker.sock'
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
  mkdir -p "$root/var/lib/asagiri-daemon" "$root/etc"
  chmod 700 "$root/var/lib/asagiri-daemon"
  conf=$root/etc/wsl.conf
  helper_file=$root$start_helper
  line=
  if [ -f "$conf" ]; then
    conf=$(readlink -f "$conf")
    line=$(boot_command_line "$conf")
  fi
  current=
  if [ -n "$line" ]; then current=$(sed -n "${line}p" "$conf"); fi
  if ! printf '%s\n' "$current" | grep -Fq 'asagiri daemon'; then
    if [ -n "$line" ]; then
      if [ -L "$helper_file" ] || [ -e "$helper_file" ]; then
        if ! managed_helper "$helper_file"; then
          echo "Existing $helper_file differs from the Asagiri helper; keeping it intact" >&2
          exit 1
        fi
      else
        staged=$(mktemp "${helper_file}.XXXXXX")
        trap 'rm -f "$staged"' EXIT
        helper_contents > "$staged"
        chmod 755 "$staged"
        ln -T "$staged" "$helper_file"
        rm -f "$staged"
      fi
      if ! sed -n "${line}p" "$conf" | grep -Fq "=$start_helper; "; then
        # Migrate the exact entry appended by previous installers after the
        # distro's original command. Its removal leaves the earlier line intact.
        if grep -Fxq "$(boot_entry | tail -n 1)" "$conf"; then
          remove_legacy_entry "$conf"
        fi
        sed -i "${line}s|=|=$start_helper; |" "$conf"
      fi
    else
      boot_entry >> "$conf"
    fi
  fi
  if [ -z "$root" ]; then
    pkill -f '/usr/local/bin/asagiri daemon' 2>/dev/null || true
    export HOME=/var/lib/asagiri-daemon ASAGIRI_SOCKET=/var/lib/asagiri-daemon/.asagiri/run/docker.sock
    nohup /usr/local/bin/asagiri daemon </dev/null >/var/log/asagiri.log 2>&1 &
    daemon_pid=$!
    # Keep this WSL launch session alive until the daemon serves requests.
    attempts=0
    until /usr/local/bin/asagiri daemon-ping 2>/dev/null; do
      attempts=$((attempts + 1))
      if ! kill -0 "$daemon_pid" 2>/dev/null || [ "$attempts" -ge 15 ]; then
        echo "Asagiri did not become ready on $ASAGIRI_SOCKET; see /var/log/asagiri.log" >&2
        exit 1
      fi
      sleep 1
    done
  fi
fi

if [ "$with_cli" = 1 ]; then
  if [ -n "$root" ]; then
    HOME="${HOME:-/var/lib/asagiri-daemon}" "$root/usr/local/bin/asagiri" install-cli --if-missing --root "$root"
  else
    HOME=/var/lib/asagiri-daemon /usr/local/bin/asagiri install-cli --if-missing
  fi
fi

echo "Asagiri runs in WSL on /var/lib/asagiri-daemon/.asagiri/run/docker.sock"
