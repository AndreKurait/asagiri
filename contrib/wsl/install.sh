#!/bin/sh
# Asagiri on Windows: run inside a WSL2 distro, as root, from the directory that
# holds the Linux build (cargo xtask windows; x86-64, or arm64 with --arch arm64):
#   wsl -d Ubuntu -u root sh ./install.sh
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
  [ ! -L "$start_helper" ] && [ -f "$start_helper" ] && helper_contents | cmp -s - "$start_helper"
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
here=$(cd "$(dirname "$0")" && pwd)
install -m 755 "$here/asagiri" "$here/asagiri-init" /usr/local/bin/
if [ -x "$here/asagiri-forge" ]; then
  install -m 755 "$here/asagiri-forge" /usr/local/bin/
elif [ ! -e /usr/local/bin/asagiri-forge ] && [ ! -L /usr/local/bin/asagiri-forge ]; then
  ln -s asagiri /usr/local/bin/asagiri-forge
fi
if [ ! -e /usr/local/bin/kfg ] && [ ! -L /usr/local/bin/kfg ]; then
  ln -s asagiri-forge /usr/local/bin/kfg
fi
if [ -d /run/systemd/system ]; then
  cat > /etc/systemd/system/asagiri.service <<UNIT
[Unit]
Description=Asagiri container engine
After=network-online.target docker.service
[Service]
ExecStart=/usr/local/bin/asagiri daemon
Environment=HOME=/var/lib/asagiri-daemon
Environment=ASAGIRI_SOCKET=/var/lib/asagiri-daemon/.asagiri/run/docker.sock
Delegate=yes
# Container threads share this unit's budget; use per-container PID limits.
TasksMax=infinity
KillMode=mixed
Restart=on-failure
UMask=0027
[Install]
WantedBy=multi-user.target
UNIT
  systemctl daemon-reload
  systemctl enable asagiri
  systemctl restart asagiri
else
  # No systemd in this distro: start Asagiri when WSL boots it.
  conf=/etc/wsl.conf
  line=
  if [ -f "$conf" ]; then
    conf=$(readlink -f "$conf")
    line=$(boot_command_line "$conf")
  fi
  current=
  if [ -n "$line" ]; then current=$(sed -n "${line}p" "$conf"); fi
  if ! printf '%s\n' "$current" | grep -Fq 'asagiri daemon'; then
    if [ -n "$line" ]; then
      if [ -L "$start_helper" ] || [ -e "$start_helper" ]; then
        if ! managed_helper; then
          echo "Existing $start_helper differs from the Asagiri helper; keeping it intact" >&2
          exit 1
        fi
      else
        staged=$(mktemp "${start_helper}.XXXXXX")
        trap 'rm -f "$staged"' EXIT
        helper_contents > "$staged"
        chmod 755 "$staged"
        ln -T "$staged" "$start_helper"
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
echo "Asagiri runs in WSL on /var/lib/asagiri-daemon/.asagiri/run/docker.sock"
