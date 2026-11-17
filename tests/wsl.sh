#!/bin/bash
# Asagiri for Windows, without Windows: copies target/asagiri-windows-x86_64 (what
# `cargo xtask windows` makes) into an x86-64 Ubuntu container standing in
# for the WSL2 distro, runs its install.sh as a Windows user would, then
# drives the engine from a second container with only the docker CLI,
# standing in for Windows. The daemon serves only its unix socket (on
# Windows, asagiri-win.exe reaches it through `asagiri bridge`), so the second
# container shares the socket's directory. On Apple Silicon use aarch64:
# Rosetta runs the x86-64 build but has no clone3, which every container
# start needs (WSL2's kernel has it). What this cannot cover: WSL2's own
# kernel, and asagiri-win.exe's relay. Usage: tests/wsl.sh [x86_64|aarch64]
set -u
D=${D:-docker}
ARCH=${1:-x86_64}
case $ARCH in x86_64) PLATFORM=linux/amd64 ;; aarch64) PLATFORM=linux/arm64 ;; *) echo "usage: $0 [x86_64|aarch64]"; exit 2 ;; esac
DIR=$(cd "$(dirname "$0")/.." && pwd)/target/asagiri-windows-$ARCH
[ -x "$DIR/asagiri" ] || { echo "build first: cargo xtask windows (--arch arm64 for aarch64)"; exit 1; }
SOCK=/var/lib/asagiri-daemon/.asagiri/run
$D rm -f asagiri-wsl asagiri-wsl-cli >/dev/null 2>&1
$D volume rm asagiri-wsl-run asagiri-wsl-lib asagiri-wsl-store >/dev/null 2>&1
# WSL's disk is ext4; this container's own root is overlayfs, which can't be
# an overlay's upper layer, so Asagiri's state goes on volumes, as in
# linux-host.sh.
$D run -d --name asagiri-wsl --platform $PLATFORM --privileged --tmpfs /run -v asagiri-wsl-run:$SOCK \
  -v asagiri-wsl-lib:/var/lib/asagiri -v asagiri-wsl-store:/var/lib/asagiri-daemon/.local/share/asagiri ubuntu:24.04 sleep infinity >/dev/null
$D exec asagiri-wsl mkdir -p /tmp/asagiri-windows
$D cp "$DIR/asagiri" asagiri-wsl:/tmp/asagiri-windows/asagiri >/dev/null
$D cp "$DIR/asagiri-init" asagiri-wsl:/tmp/asagiri-windows/asagiri-init >/dev/null
$D cp "$DIR/install.sh" asagiri-wsl:/tmp/asagiri-windows/install.sh >/dev/null
$D exec asagiri-wsl sh -c 'cd /tmp/asagiri-windows && sh ./install.sh'
$D run -d --name asagiri-wsl-cli --network container:asagiri-wsl -v asagiri-wsl-run:/asagiri alpine sh -c 'apk add -q docker-cli curl >/dev/null 2>&1; sleep infinity' >/dev/null
for _ in $(seq 90); do $D exec asagiri-wsl-cli docker -H unix:///asagiri/docker.sock version >/dev/null 2>&1 && break; sleep 1; done
PASS=0; FAIL=0
t() {
  local name=$1 want=$2; shift 2
  local got; got=$($D exec asagiri-wsl-cli sh -c "export DOCKER_HOST=unix:///asagiri/docker.sock; $*" 2>&1 | tr -d '\r')
  if [[ "$got" == *"$want"* ]]; then PASS=$((PASS + 1)); else FAIL=$((FAIL + 1)); printf '  FAIL %s\n    want: %s\n    got:  %s\n' "$name" "$want" "$(echo "$got" | head -3)"; fi
}
# No systemd here, so install.sh must have added the WSL boot command.
if $D exec asagiri-wsl grep -q '/usr/local/bin/asagiri daemon' /etc/wsl.conf; then PASS=$((PASS + 1)); else FAIL=$((FAIL + 1)); echo "  FAIL boot-entry: no asagiri line in /etc/wsl.conf"; fi
t arch "$ARCH" "docker version --format '{{.Server.Arch}}' | sed 's/amd64/x86_64/; s/arm64/aarch64/'"
t hello "Hello from Docker!" "docker run --rm hello-world"
t run "3." "docker run --rm alpine cat /etc/alpine-release"
t internet "Example Domain" "docker run --rm alpine wget -qO- -T 10 http://example.com"
t port "Welcome to nginx" "docker run -d --name web -p 18082:80 nginx:alpine >/dev/null; for i in \$(seq 40); do curl -s localhost:18082 && break; sleep 0.5; done"
t exec "nginx version" "docker exec web nginx -v"
t port-inspect '{"80/tcp":[{"HostIp":"","HostPort":"18082"}]}' "docker inspect -f '{{json .HostConfig.PortBindings}}' web"
# What the registry serves now, for update checkers (#257).
t distribution '"mediaType":"application/vnd.oci.image.index.v1+json"' "curl -s --unix-socket /asagiri/docker.sock http://d/v1.47/distribution/library/alpine:3.21/json"
t distribution-missing "404" "curl -s -o /dev/null -w '%{http_code}' --unix-socket /asagiri/docker.sock http://d/v1.47/distribution/library/no-such-image-asagiri-test/json"
# A copy into a created container, then its start, mounts the same upper
# dir twice in a row: kernels with overlayfs index on (Arch) refused the
# second with EBUSY (#227). A renamed directory must survive a commit.
t cp-then-start "failed 0" "f=0; for i in 1 2 3 4 5; do id=\$(docker create alpine sleep 30); docker cp /etc/hostname \$id:/f >/dev/null 2>&1 || f=\$((f+1)); docker start \$id >/dev/null 2>&1 || f=\$((f+1)); docker rm -f \$id >/dev/null; done; echo failed \$f"
t commit-renamed-dir "kept" "docker rm -f asagiri-rename >/dev/null 2>&1; docker run --name asagiri-rename alpine mv /etc/apk /etc/apk2; docker commit asagiri-rename asagiri-rename-test >/dev/null; docker rm -f asagiri-rename >/dev/null; docker run --rm asagiri-rename-test sh -c 'test -f /etc/apk2/repositories && echo kept'; docker rmi asagiri-rename-test >/dev/null"
# A start that fails once its network is up leaves no name behind (#325).
t failed-start-no-dns "none" "docker network create asagiri-dnsfail >/dev/null 2>&1; docker rm -f asagiri-dnsbad >/dev/null 2>&1; docker run -d --name asagiri-dnsbad --network asagiri-dnsfail --sysctl net.ipv4.asagiri_no_such_key=1 alpine sleep 60 >/dev/null 2>&1; docker run --rm --network asagiri-dnsfail alpine sh -c 'nslookup asagiri-dnsbad 2>&1 | grep -qE \"^Address: [0-9.]+\$\" && echo answered || echo none'; docker rm -f asagiri-dnsbad >/dev/null 2>&1; docker network rm asagiri-dnsfail >/dev/null"
t network-dns "PONG" "docker network create wn >/dev/null 2>&1; docker run -d --name db --network wn redis:7-alpine >/dev/null; sleep 2; docker run --rm --network wn redis:7-alpine redis-cli -h db ping"
t volume "kept" "docker run --rm -v wv:/d alpine sh -c 'echo kept > /d/f' && docker run --rm -v wv:/d alpine cat /d/f"
# A fresh named volume is filled from the image while the container starts.
# `docker run -d` must not return before the container's root is in place, or
# an immediate exec resolves users against the host's /etc/passwd (#311).
t volume-user-ready "passed passed passed" "docker run --name ready-seed alpine sh -c 'adduser -D dev && mkdir /payload && dd if=/dev/zero of=/payload/blob bs=1M count=64' >/dev/null && docker commit -c 'USER dev' ready-seed asagiri-test/ready:1 >/dev/null && docker rm -f ready-seed >/dev/null; for i in 1 2 3; do v=ready-vol-\$i; c=\$(docker run -d --mount type=volume,source=\$v,target=/payload asagiri-test/ready:1 sleep 60); if docker exec --user dev \$c id >/dev/null 2>&1; then printf 'passed '; else printf 'failed '; fi; docker rm -f \$c >/dev/null; docker volume rm \$v >/dev/null 2>&1; done; docker rmi asagiri-test/ready:1 >/dev/null; echo"
t seccomp "Seccomp:	2" "docker run --rm alpine grep Seccomp: /proc/self/status"
t cleanup "web" "docker rm -f web db"
# The agent (asagiri-init under the daemon) dies with nobody asking (#50):
# `always` and `unless-stopped` come back by themselves; no policy, or a
# `docker stop`, stays down.
t crash-setup "ok" "for p in always unless-stopped no; do docker run -d --name cr-\$p --restart \$p alpine sleep 1d >/dev/null; done; docker run -d --name cr-user --restart always alpine sleep 1d >/dev/null; docker stop -t 0 cr-user >/dev/null && echo ok"
if $D exec asagiri-wsl sh -c 'kill -9 $(pgrep -x -P "$(pgrep -xo asagiri)" asagiri-init)'; then PASS=$((PASS + 1)); else FAIL=$((FAIL + 1)); echo "  FAIL crash-kill: no agent to kill"; fi
t crash-recovers "cr-always=true cr-unless-stopped=true cr-no=false cr-user=false" "sleep 4; for c in cr-always cr-unless-stopped cr-no cr-user; do printf '%s=%s ' \$c \$(docker inspect -f '{{.State.Running}}' \$c); done"
# Removing a container the crash stopped, or one never started, deletes its
# writable layer from the engine's disk.
for c in crash created; do
  if [ $c = crash ]; then id=$($D exec asagiri-wsl-cli sh -c 'export DOCKER_HOST=unix:///asagiri/docker.sock; id=$(docker inspect -f "{{.Id}}" cr-no); docker rm cr-no >/dev/null; echo $id')
  else id=$($D exec asagiri-wsl-cli sh -c 'export DOCKER_HOST=unix:///asagiri/docker.sock; id=$(docker create alpine true); docker cp /etc/hostname $id:/f >/dev/null; docker rm $id >/dev/null; echo $id'); fi
  if [ -n "$id" ] && $D exec asagiri-wsl sh -c "for i in \$(seq 20); do test -e /var/lib/asagiri/containers/$id || exit 0; sleep 0.1; done; exit 1"; then PASS=$((PASS + 1)); else FAIL=$((FAIL + 1)); echo "  FAIL $c-rm-frees-layer: ${id:-no id} still on disk"; fi
done
t crash-cleanup "cr-always" "docker rm -f cr-always cr-unless-stopped cr-user"
$D rm -f asagiri-wsl asagiri-wsl-cli >/dev/null
$D volume rm asagiri-wsl-run asagiri-wsl-lib asagiri-wsl-store >/dev/null 2>&1
echo "$PASS passed, $FAIL failed"
[ "$FAIL" = 0 ]
