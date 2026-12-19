# Features

What Asagiri supports today, through the `asagiri` Docker context.

## Platforms

Apple silicon and Intel Macs (macOS 12.3+), Windows 10 and 11 (x86-64 and Arm, through WSL 2), and Linux (.deb and .rpm, tested on Ubuntu and Fedora).
## What works

On macOS, Linux, and Windows with the Asagiri WSL distro, `asagiri scan IMAGE` scans a local image using the desktop scanner and its vulnerability database. Use `--json` for a machine-readable report or `--history` to read saved scans for that image without refreshing the database. A completed scan exits successfully even when it finds vulnerabilities. Missing images, invalid arguments, and scanner failures return an error. Progress and errors go to standard error.

- **Containers**: `run` (`--rm`, `-d`, `-it`, `-e`, `-u`, `-w`, `--name`,
  `--restart`, `--entrypoint`), `exec`, `logs`, `attach`, `stop`, `kill`,
  `restart`, `rm`, `wait`, `rename`, `pause`/`unpause`, `update`, `stats`,
  `top` (default `-ef` columns), `diff`, `export`, `commit`, `cp` (both ways, running or not),
  `container prune`; records survive a daemon restart; filters on every list;
  healthchecks (`--health-cmd`, `--health-*`, including
  `--health-start-interval`, and `ps --filter health=`)
- **Limits and security**: `--memory`, `--cpus`, `--cpu-shares`,
  `--pids-limit`, `--shm-size`; Docker's default capabilities and a default
  seccomp filter; on Linux hosts with AppArmor enabled, `asagiri-default`
  AppArmor confinement (`--security-opt apparmor=unconfined|<profile>`);
  `--cap-add`/`--cap-drop`, `--privileged`, `--read-only`,
  `--security-opt seccomp=unconfined` or `seccomp=<profile.json>`, and
  `no-new-privileges`. An explicit `seccomp=unconfined` request skips the
  default container profile. Privileged containers and containers with a
  custom profile also retain Asagiri's boundary filter, which blocks
  `io_uring` and vsock sockets even in unconfined containers. On native
  Linux, workloads use the host kernel and can also inherit restrictions
  from the agent's launch environment, such as an enclosing seccomp filter.
  The host kernel's `kernel.io_uring_disabled` setting is a separate
  restriction. Container security options leave these restrictions in place.
  As on Docker, a container that is not privileged gets Docker's masked paths
  (`/proc/kcore`, `/proc/keys`, `/proc/timer_list`, `/sys/firmware` and the
  others Docker lists) and read-only paths (`/proc/bus`, `/proc/fs`,
  `/proc/irq`, `/proc/sys`, `/proc/sysrq-trigger`); `docker inspect` shows
  them as `MaskedPaths` and `ReadonlyPaths`. The API's `MaskedPaths` and
  `ReadonlyPaths` replace these lists, and
  `--security-opt systempaths=unconfined` removes both, as `--privileged`
  does (the Kiri-378 report: bubblewrap in a container needs it). Use it only for
  containers you trust: it leaves `/proc/sys` writable, so root in the
  container can change kernel settings for the whole VM, and on Linux for
  the host itself.
- **Networking**: a default bridge, user networks with DNS by name and
  alias, `--internal` networks (isolated by nftables and embedded DNS, with
  `-o com.docker.network.bridge.gateway_mode_ipv4=isolated` or
  `inhibit_ipv4=true` leaving the host off the network),
  `-o com.docker.network.bridge.enable_icc=false`,
  `-o com.docker.network.bridge.host_binding_ipv4=<ip>`,
  `network connect`/`disconnect` (as with Docker, a container can
  leave any of its networks, its first one too: another of its networks
  then gives its default route, and with none left it has no network, as
  with `--network none`; a running container leaves a first network of the
  bridge driver in place, and is stopped first to leave one of another
  driver), `--network host|none`, `-p`/`-P`
  (TCP and UDP) on Linux and Mac interfaces (`-p 127.0.0.1:8080:80`
  keeps a port local; Windows bindings are inside WSL, as described below), `--add-host`, `host.docker.internal`
  (on a Mac it reaches the Mac's own 127.0.0.1 and ::1 over TCP, and over UDP
  too with `ASAGIRI_HOST_UDP=on` in the daemon's environment, see
  [Mac loopback services](mac-host-loopback.md); for untrusted workloads such
  as CI jobs, `ASAGIRI_HOST_LOOPBACK=off` in the daemon's environment turns
  that off, and only Asagiri's build mirror stays reachable there),
  `--network container:<name>` (Compose `network_mode: service:x`; as with
  Docker, if that container restarts, the ones sharing its network keep the
  old, now empty namespace until they are restarted too), IPAM (`--subnet`,
  `--gateway`, `--ip-range`, `--aux-address`), `--ip`, `--mac-address`,
  `--dns`, `--dns-search`, `--dns-option`, `--domainname`, `--link`,
  `--ipv6` (Compose `enable_ipv6`: an IPv6 subnet beside the IPv4 one, from
  `--subnet` or a /64 of Asagiri's own under fd00::/8; the default bridge stays
  IPv4-only, as Docker's does), and
  `http://<name>.asagiri.local` once you turn it on (the app asks on first open;
  Settings → Domains changes it), or `http://<name>.asagiri.localhost` with no
  setup. Compose services answer at `<service>.<project>.asagiri.local`, and a
  `dev.asagiri.domain=api.myapp` label picks a container's own names; HTTPS too
  (`https://<name>.asagiri.local`), with Asagiri's own certificate authority in
  `~/.asagiri/tls`, whose name constraints allow only `*.asagiri.local` and
  `*.asagiri.localhost` (Settings → Domains → HTTPS asks macOS to trust it).
  The routers' ports from the terminal: `asagiri domains` shows them,
  `asagiri domains set --http 8080 --https 8443` moves them with no restart,
  `asagiri domains reset` puts back 80 and 443
- **Storage**: named and anonymous volumes, bind mounts of Mac paths
  (virtiofs), `--tmpfs`, `--mount`, `volume` commands; local volumes that bind
  a folder (`driver_opts: {type: none, o: bind, device: /path}`);
  local-driver volumes with `driver_opts` `type=nfs` mount a remote NFS
  export — NFSv4 (minorversion 4.0 and 4.1) and NFSv3, honouring `addr=`,
  `nfsvers=`, `hard`/`soft`, `timeo`, `retrans`, `ro`/`rw` and `noatime`;
  LUKS / `dm-crypt` in the guest kernel (`CONFIG_DM_CRYPT`). Mac bind sources in
  `/Users`, `/Volumes`, `/private`, `/tmp`, `/var/folders`, `/opt` and
  `/usr/local` use the Mac's files. Other paths stay in the Linux VM.
  On Apple Silicon macOS 26.7.3, `chown` on a writable Mac bind mount can
  return success while the file still appears owned by root inside the container.
  Use a named volume for data whose ownership must change to a container UID.
  The Mac share uses 1 MiB read-ahead for sequential reads; cache coherence
  and read-only mounts are unchanged. Other filesystems keep their settings.
  New named and anonymous `--mount` volumes keep requested labels and local
  driver options. Existing volumes keep their own metadata.
- **Images**: `pull` (with `docker login` credentials), `push`, `tag`,
  `save`, `load`, [`import`](docker-import.md) (tar/gzip root filesystems, from a file, stdin or an
  HTTP(S) URL), `history`, `search`, `image prune`, `system df`;
  **amd64 images run through Rosetta** on Apple silicon. Intel release builds
  package a [source-built QEMU emulator](qemu-emulation.md) for arm64 images,
  with its matching source archive and dependency licenses. Native Intel Mac
  VM execution remains unverified. `--platform` is honoured. Docker Hub
  pulls (and Dockerfile `FROM`s) can go through pull-through mirrors, in
  order, from Settings → Registry mirrors or `asagiri registry-mirror`; other
  registries are pulled directly
- **Registry configuration** — `asagiri config` saves validated private-registry
  exceptions, mirrors and per-pull/push transfer limits. See
  [Registry configuration](registry-configuration.md).
- **Proxy**: Settings → Network and `asagiri proxy` (`status`, `set`, `system`,
  `off`, `import PATH`, `example`) manage the daemon's `proxy.json`
  (`~/.asagiri/proxy.json` on macOS or a user-run daemon;
  `/var/lib/asagiri-daemon/.asagiri/proxy.json` under Linux `asagiri.service` and
  Windows WSL). Changes apply at once without restarting `asagiri.service`, and
  startup logs report the `proxy.json` path, active proxy settings (with
  credentials stripped), and any validation problems.
- **Builds**: `docker build` / `buildx build` through the
  [built-in Docker driver](buildkit.md), with direct image loading, secrets,
  caching, file exports and cancellation. The existing docker-container
  builder shares the managed BuildKit and cache. BuildKit stops when idle;
  image loading supports one platform per build. On Apple silicon, amd64
  build steps run through Rosetta too
  - **Forge, an optional build engine** (`asagiri build`): builds the image
    inside Asagiri's engine, reading the folder in place, with no BuildKit.
    Forge is a separate build-engine program, `asagiri-forge`, that Asagiri
    does not bundle and has no download address for: it is **off by default**
    and does nothing until you turn it on and provide the program yourself (a
    local copy, found by `ASAGIRI_FORGE_BIN` or the places the engine looks,
    or a release feed you set in `ASAGIRI_FORGE_UPDATE_URL` together with
    `ASAGIRI_FORGE_AUTO_INSTALL=1`). A
    build it can't do yet goes to BuildKit,
    with a line saying why, and with no Forge program installed every build
    goes to BuildKit. With it off, `asagiri build` uses BuildKit, as before.
    Three ways to turn it on: `asagiri builder use forge` (or Settings →
    Builds → "Build with Forge"), which stays on; `ASAGIRI_NATIVE_BUILD=1` in
    a terminal; or `asagiri build --builder forge` for one build (`asagiri`
    is taken as another name for `forge` in both places). The first one given
    wins: `--builder`, then `ASAGIRI_NATIVE_BUILD`, then the setting, so
    `--builder buildkit` or `ASAGIRI_NATIVE_BUILD=0` picks BuildKit even when
    it is on. `asagiri builder` shows which one builds. Plain `docker build`
    is unchanged: `asagiri build-with docker|asagiri` only chooses which engine's
    BuildKit `docker build` runs on (another engine's, or Asagiri's), and
    never turns on Forge. Its limits, each an error that names
    it: a Dockerfile is read and planned first in a separate process with
    no network, no file access and at most 1 GiB of memory and 5 minutes;
    up to 10,000 stages, 100,000 instructions, 512 image lookups, 16 rounds
    of ONBUILD triggers and 256 MiB of expanded text per build; at most 8
    stages build at once, and as many builds at once as the engine has
    CPUs (2 to 8; `ASAGIRI_NATIVE_BUILDS` changes it), the rest waiting in
    line
- **Compose**: `up` (including `--build` and `--wait`), `down`, `ps`, `logs`,
  `exec`, `build:`, healthchecks, `depends_on` conditions
  (`service_healthy`, `service_completed_successfully`), `platform:`,
  multiple networks, events; a project's **Variables** tab (turned on
  there, off by default) defines `KEY=VALUE` pairs that Asagiri hands to every
  `docker compose` run of that project, so `${NAME}` in the file resolves to
  them. They take precedence over the folder's `.env` and `--env-file`, are
  kept with the opened-file list in Asagiri's state folder in plain text, and
  are cleared when the project is removed or forgotten
- **Swarm (one node)**: `docker swarm init`, `docker service` (`create`,
  `ls`, `ps`, `inspect`, `scale`, `update`, `rollback`, `logs`, `rm`),
  `docker stack deploy`/`rm`, `docker secret`, `docker config`, `docker
  node ls`/`inspect`/`update`, and `--driver overlay` networks. Asagiri is the
  swarm's only node and its leader. A service's tasks are containers named
  and labelled as Docker names them, kept as the spec says: replicas or
  global, restart policy, placement constraints, rolling updates
  (parallelism, delay, stop-first or start-first, monitor, failure action)
  and rollbacks. A service's name resolves on its networks to its tasks
  (`tasks.<name>` too). `--publish` works in host mode
  (`--publish published=PORT,target=PORT,mode=host`) and is bound on
  127.0.0.1 only, since Swarm's port settings have no address; the ingress
  mode (the default) is refused with an error, as Asagiri opens no listener
  of its own for a swarm. Secrets are mounted at
  `/run/secrets/<name>`, configs where their target says. Self-hosted
  platforms that run on Swarm, such as Dokploy, install and deploy on it.
  Not here: joining another node, autolock, job services, and a virtual IP
  per service (a name resolves to the tasks' own addresses, as with
  `--endpoint-mode dnsrr`). Secrets are kept in `swarm.json` in Asagiri's data
  folder, readable only by you, not encrypted as in Docker's Raft log
- **USB devices (beta)**: the USB tab hands a device (a serial adapter, a
  Zigbee stick, a development board) to your containers on Mac, Windows and
  Linux, and shows where it is inside Linux with the `--device` line to
  copy. On a Mac, a device that drops off the bus while attached (the board
  resets, or the Mac sleeps) is attached again when it comes back
- **Mac integration**: container files at `~/Asagiri` in Finder (read-only
  NFS, always current), SSH agent forwarding at
  `/run/host-services/ssh-auth.sock`
- **Memory on macOS**: a balloon gives unused memory back while running,
  reserves active and mapped file cache, and waits 30 seconds after memory
  pressure or substantial cache refaults before shrinking again. Cold,
  unmapped cache remains reclaimable. The
  VM sleeps after 60 s idle (the daemon stays at ~15 MB; waking takes
  ~0.15 s). On Windows, Stop stops Asagiri's engine and containers; WSL can
  remain running and retain memory. The stopped engine's memory reading
  does not measure the resident WSL VM.
- **The window**: containers, images, volumes and networks, with Compose
  projects grouped (start, stop, restart or remove a whole project); each
  container has its own page with details, live logs (find, level filter),
  a command line (and "Open in Terminal" for a full shell) and its files
  (preview, Save to Downloads, Show in Finder); Settings for fonts, text
  size, starting at sign-in, stopping the engine when Asagiri quits, the VM's
  CPUs, memory, swap and disk image size (`~/.asagiri/vm.json`, used from the VM's
  next start; `ASAGIRI_CPUS`, `ASAGIRI_MEMORY_MIB`, `ASAGIRI_SWAP_MIB` and `ASAGIRI_DISK_GB`
  override it; the disk grows online on boot and never shrinks) and local names
- **Guest swap on macOS**. The VM keeps 1 GiB of swap on its data disk
  unless told otherwise. To use 512 MiB instead, add `"swap_mib": 512` to the
  existing JSON object in `~/.asagiri/vm.json` (or set it in Settings →
  Resources); `ASAGIRI_SWAP_MIB` in the daemon's environment overrides it.
  The setting takes effect on the next VM boot. Set it to `0` to disable swap.
- **AI clients**: an [MCP server over local stdio](integrations.md), disabled
  until enabled in Settings or the CLI. Read permissions cover bounded
  container information and recent logs; starting, stopping and restarting
  existing containers requires a separate permission.
- **Local browser**: `asagiri web` serves a password-protected interface on
  loopback after explicit setup. Browse containers, images, volumes and
  networks, inspect bounded metadata, and read recent logs. Start, stop and
  restart require a separate permission. Access is independent of MCP;
  see [setup and permissions](integrations.md#local-browser).
- **Menu bar**: Asagiri stays in the menu bar (or the tray on Windows and Linux)
  when its window closes, with the VM's state, running containers (click one
  to open it) and Start/Stop (`asagiri engine start | stop | restart | status [--json]`
  controls and inspects the engine from the terminal without waking a sleeping VM);
  Settings → Appearance → Closing the window can
  either keep the window hidden or free its page's memory until opened again
- **Kubernetes**: `asagiri k8s start` — a single-node k3s cluster in one
  container, ready in ~20 s, as the `asagiri` kubectl context
- **Linux machines**: `asagiri machine create dev --distro ubuntu` and
  `asagiri machine shell dev` — your user, sudo, and `/Users` at the same path;
  with `--image`, an image user that already has your uid and a home of its
  own outside `/Users` keeps its name and home (a machine brought over from
  OrbStack); `--home local` puts your home on the machine's own disk instead
  (`/home/<user>` on a Mac, `/var/home/<user>` on Linux; case-sensitive, so
  a kernel tree checks out whole), with the homes folder still mounted; on Windows the
  machine's user is root in `/root` already; `docker container prune` and
  `docker system prune` leave a stopped machine alone (`asagiri machine delete`
  removes it, home and all)
- **The app**: `cargo xtask app` builds `Asagiri.app` with the `docker` CLI,
  Compose and buildx inside; opening it runs `asagiri setup` (docker context,
  LaunchAgent, build builder, and linking Compose and buildx into
  `~/.docker/cli-plugins` only when no plugin of that name is already
  installed, leaving other engines' plugins untouched and removing any earlier
  Asagiri entry from `cliPluginsExtraDirs`; `asagiri setup --uninstall` removes
  Asagiri's plugin links) and the window; `asagiri update` installs new
  releases after checking their SHA-256 and signature. When an update feed is
  configured (`ASAGIRI_UPDATE_URL`; there is none by default, and then nothing
  is checked or downloaded), after 14 days without the window on screen (macOS
  and Windows) the automatic check downloads a newer release by itself behind
  a whole-window "update first" screen and asks before it restarts
  (Settings › About or `asagiri update --when-away off`)
- **Linux hosts**: the same `asagiri` with no VM — the agent runs on the host's
  kernel (`cargo xtask linux`, `contrib/linux/asagiri.service`); arm64 and
  x86-64; `tests/linux-host.sh` checks it. Packaged as `.deb` and `.rpm`
  (`packaging/linux`): `asagiri` with the docker CLI, Compose and buildx, or
  `asagiri-lite` for the engine alone. Membership of the `asagiri` group is
  root-equivalent, exactly like the `docker` group
- **Windows**: the x86-64 Linux build in a WSL2 distro, and `asagiri-win.exe`,
  which serves the API on `npipe:////./pipe/asagiri` (the `asagiri` docker
  context) and carries it into WSL over one `wsl.exe … asagiri bridge`, so it
  needs no change to WSL's or Windows' network settings (`cargo xtask
  msi` builds `target/Asagiri-<version>-x86_64.msi`, a per-user installer
  around `target/asagiri-windows-x86_64`; `asagiri.ps1` in that folder installs
  the same without an MSI). Not TCP:
  WSL's localhost relay drops half-closes, and `docker run` loses its
  output. Settings → Resources → WSL integration exposes per-distro engine
  sockets under `/mnt/wsl/asagiri/sockets/<distro>/docker.sock` (linked from
  `/var/run/docker.sock` and an `asagiri` Docker context when no `dockerd` is
  running in that distro) and translates bind mounts from each enabled WSL 2
  distro's Linux filesystem through `/mnt/wsl/asagiri/roots/<distro>` (off by
  default; Windows paths like `\\wsl.localhost\<distro>\…` work too). Windows stays on WSL 2: a separate libkrun / Windows Hypervisor
  Platform VM backend is not planned, as upstream Kiri also decided
  ([Kiri #336](https://github.com/libracoder/kiri/issues/336),
  [#155](https://github.com/AndreKurait/asagiri/issues/155))

Kubernetes LoadBalancer services are published on `localhost` by default.
On macOS, if the daemon reports permission denied for a port below 1024,
choose an unused Service port above 1023 and keep the workload's `targetPort`.
macOS lets only root bind `127.0.0.1` or `::1` below port 1024. The daemon
logs that warning once per port until the reason changes. `docker run -p
127.0.0.1:444:80` fails the same way, with a message that names the limit.
Asagiri keeps the address you asked for and never widens a localhost
binding to `0.0.0.0`. Upstream Kiri does that and filters peers in user
space ([Kiri #904](https://github.com/libracoder/kiri/pull/904)), which
leaves the port open on the LAN, so Asagiri does not adopt it. To use a low
port anyway, publish it on all interfaces on purpose: `asagiri k8s set --lan
on`, or `-p 0.0.0.0:444:80`
([#227](https://github.com/AndreKurait/asagiri/issues/227)).
The domain router settings (`ASAGIRI_HTTP_PORT` and `ASAGIRI_HTTPS_PORT`)
control the router's own listeners. Kubernetes reads its host-facing ports
from the Service's `spec.ports`. For example, with the router on 8080 and
8443 and Traefik listening on 8000 in its pod, set the Service's `port` to
8444 and `targetPort` to 8000. Traefik then accepts HTTP on `127.0.0.1:8444`.


`asagiri machine create NAME --systemd` boots systemd as the machine's init.

`docker top` accepts its default columns; other `ps_args`, such as `aux` or
`-eo pid,rss,args`, return an explicit error. Custom process columns and RSS
reporting through `top` are not implemented.

Resource limits apply to individual containers. Buildx's default
`/docker/buildx` parent groups its containers under `docker/buildx` inside
Asagiri's delegated cgroup tree. Its aggregate counters and limits are
available there; container updates, pause, exec and stats use their child
cgroups. Other aggregate parent cgroups
(`--cgroup-parent` / `HostConfig.CgroupParent`) and user namespace remapping
(`--userns=private` or `auto`) are not implemented. Asagiri rejects those
requests with HTTP 400. An omitted user namespace setting or `--userns=host`
uses the engine's existing user namespace. Container root is not remapped to
an unprivileged host UID. Custom bridge interface names
(`com.docker.network.bridge.name`) also return HTTP 400; the engine owns its
bridge names. Inter-container communication controls (`enable_icc`) are
supported on IPv4 and IPv6 bridge networks.

On Windows, ports bind inside WSL. A wildcard binding (`0.0.0.0`, `::`, or
an omitted address) produces a warning because it does not configure Windows
LAN forwarding. Explicit non-loopback host addresses return a clear
unsupported-address error. Windows reachability depends on WSL's networking
configuration; Asagiri does not install Windows forwarding or firewall rules.

## Releases

Asagiri releases are hosted on GitHub, with verified download links on the
[installation page](https://andrekurait.github.io/asagiri/install/). Current
Mac packages are ad hoc signed and not notarized by Apple. The release
workflow supports [Developer ID signing and notarization](macos-signing.md)
once the project's Apple credentials are configured. Every file and
feed names its architecture: `Asagiri-<version>-arm64.dmg`, `Asagiri-<version>-arm64.tar.gz`
and `latest-mac-arm64.json` for Apple silicon (`-x86_64` for Intel Macs),
`Asagiri-<version>-x86_64.msi` / `-arm64.msi` with `latest-windows-x86_64.json` /
`latest-windows-arm64.json` for Windows. Each app reads only its own feed. The published DMGs bundle the Docker
CLI, Compose, and Buildx. `cargo xtask app-lite` can build a local smaller app
that downloads pinned CLI versions on first launch, but this is not a separate
published Mac release asset.

## Company certificates

Asagiri trusts the root certificates of the operating system and the Mozilla set that Asagiri bundles. This applies to pulls, pushes, `docker login`, the update check, CLI and grype downloads, and `asagiri share` (the connection to your share server). A registry signed by a company root certificate works when the system trusts that certificate.

- **macOS**: Asagiri reads the trust settings of the user, admin and system keychains. Mark the root certificate as trusted, for example: `sudo security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain ca.pem`
- **Linux**: Asagiri reads the system CA bundle, for example in `/etc/ssl/certs`.
- **Windows**: pulls run in the engine in WSL 2, away from the Windows certificate store, so the Asagiri window copies the store into the engine: the root certificates of the current user (which include the machine's and those Group Policy adds) that the bundled set lacks, and the certificates in the Disallowed store (as well as bundled roots disabled for Server Authentication). It sends them when the engine starts and every minute while Asagiri runs, and the engine keeps them for its next start. `asagiri share` uses the Windows certificate store of the current user. Trust the company root certificate in Windows, for example `certutil -user -addstore Root ca.cer`; pulls trust it within a minute.

A root certificate that an administrator distrusts stays distrusted, even though the bundled Mozilla set has it:

- **macOS**: "Never Trust" in the user or admin trust settings. Settings in the system domain are not read.
- **Windows**: the certificates in the Disallowed store (and bundled roots disabled for Server Authentication in `ROOT`), for `asagiri share` and for pulls in the engine (only the engine in WSL accepts Windows roots, and only from Asagiri on Windows; a native Linux engine, containers, and other WSL distros are refused). A re-issued copy of a distrusted self-issued root, with the same subject and public key, is distrusted too; a distrusted cross-certificate leaves the self-signed root it shares a key with trusted.
- **Linux**: there is no list of distrusted certificates to read. A Mozilla root certificate that you remove from the system bundle (for example with `!` in `/etc/ca-certificates.conf`) is still trusted through the bundled set.

Asagiri does not check online revocation (CRL or OCSP).

NOTE: If `SSL_CERT_FILE` or `SSL_CERT_DIR` is set, Asagiri reads the root certificates there instead of the system store, as OpenSSL does. The bundled Mozilla set stays in use, so these variables add root certificates and cannot limit trust to a private CA only. Asagiri writes a warning when this occurs, and a company CA trusted in the keychain or system store is then not trusted.

If the system store causes a problem, set `ASAGIRI_TLS_ROOTS=webpki`. Asagiri then trusts only the bundled Mozilla set, as before: nothing is read from the system, so the roots an administrator distrusted are trusted again too. The Asagiri app and the daemon do not read your shell environment; set the variable for them and restart Asagiri:

- **macOS**: `launchctl setenv ASAGIRI_TLS_ROOTS webpki`
- **Linux**: `sudo systemctl edit asagiri`, add `Environment=ASAGIRI_TLS_ROOTS=webpki` under `[Service]`, then `sudo systemctl restart asagiri`.

To trust a private certificate authority for your share server only, set `ASAGIRI_SHARE_CA` to a PEM file of extra root certificates. Asagiri adds them to the trusted roots for that server only; a file that does not parse is an error, not a silent skip.

## Known issues

- **Mac: an attached USB device leaves your containers while the Mac
  sleeps.** macOS takes USB devices off the bus when it sleeps, so a device
  such as `/dev/ttyACM0` is gone from containers until the Mac wakes. Asagiri
  then attaches it again by itself. Asagiri doesn't keep the Mac awake for a
  device, since that would drain a laptop's battery. For a long job that
  runs unattended (flashing boards, logging a serial port), keep the Mac
  awake while it runs: `caffeinate -s` in a terminal (on power), or turn on
  "Prevent automatic sleeping when the display is off" in System Settings
  (Battery › Options on a laptop, Energy on a desktop Mac).

- **`--sysctl net.core.rmem_max` and its three neighbours apply to the
  whole VM.** Linux keeps `net.core.rmem_max`, `net.core.wmem_max`,
  `net.core.rmem_default` and `net.core.wmem_default` once for every
  network namespace, so no container can have its own. In the VM (Mac)
  Asagiri raises the VM's value to the one a container asks for, as Caddy
  and other QUIC servers need, and never lowers it: every container then
  gets the highest value any container asked for, until the VM restarts.
  A container may ask for at most 67108864 (64 MiB); a higher value is
  refused when the container is created, with an error that names the limit.
  On Linux, and on Windows where the engine runs in its WSL distro, there
  is no VM of Asagiri's own: these are the host's (or WSL's) limits, so
  Asagiri refuses them with an error that says so; set them there with
  `sysctl -w` instead. As with Docker, they are refused with `--network host`.

- **`host-gateway` requires the built-in Docker driver.** Use
  `asagiri build --add-host name:host-gateway .` after setup, or explicitly
  select the Asagiri context's Docker builder. Buildx still rejects this
  special value for an explicitly selected docker-container builder.

- **Multi-platform image loading is not supported.** Build and load each
  platform separately with `--platform`. Multi-platform file exports require
  a docker-container builder. Asagiri's `docker load` reads OCI image-layout
  archives (`docker load -i image.tar`); see
  [platforms and image loading](buildkit.md#platforms-and-image-loading).

- **WASI/Wasm images do not run.** Asagiri runs Linux containers only.
  An image whose OS is `wasi` or whose architecture is `wasm` (for example
  `wasi/wasm`) can be pulled and inspected, but creating a container from it
  is refused with an error that says so. Running WebAssembly would
  need a separate runtime with its own isolation, networking and resource
  accounting, and is not planned; upstream Kiri declined it too
  ([Kiri #478](https://github.com/libracoder/kiri/issues/478),
  [#230](https://github.com/AndreKurait/asagiri/issues/230)). To run a Wasm
  module, use a Linux image that bundles a Wasm runtime such as wasmtime or
  WasmEdge.

- **A build's `not found` error can require a network check.** The managed
  builder tries Asagiri's local image mirror before the registry. A mirror
  miss and an unreachable registry can hide the underlying network failure.
  Pulling a base image does not guarantee an offline build: registry tags
  and original registry digests can still require registry access. Use an
  already cached image to check DNS on the builder's default bridge, for
  example:
  `docker --context asagiri run --rm --pull=never alpine:3.21 nslookup registry-1.docker.io`.
  A successful DNS lookup alone does not establish registry HTTPS access
  or valid credentials.

- **`type=cifs` (SMB) volumes don't mount yet.** Asagiri's guest kernel has no
  CIFS client, so a local-driver volume with `driver_opts: {type: cifs}`
  fails the same way NFS-backed volumes did before NFS support landed.
  SMB support is a separate change.

- **`asagiri build` from a git address is built by BuildKit, not by
  Forge.** With Forge turned on, a build whose context is a git address
  (`asagiri build https://…/project.git`) or whose Dockerfile has
  `ADD <git address>` goes to BuildKit for now, with a line saying why.
  Everything else is built by Forge as before.

- **Mac: VPNs and security network extensions, through the host egress
  relay.** Traffic that leaves the VM through Apple's NAT does not follow
  routes a VPN or a security network extension adds on the Mac. So Asagiri
  relays outbound IPv4 TCP for those destinations through the Asagiri
  process on the Mac (vsock port 1038), where the Mac's own routes and
  filters apply. By default (`auto`) it relays the prefixes the Mac routes
  into a tunnel interface (`utun*`, `ipsec*`, `ppp*`, `gpd*`, `feth*`) plus
  198.18.0.0/15, and it relays every destination when the tunnel takes the
  default route, when a third-party network extension is active, or when
  shared NAT is off. Narrower LAN routes inside a VPN prefix stay on NAT.
  Asagiri follows routing changes while it runs, so a VPN that connects
  later is picked up without a restart. UDP, ICMP and IPv6 still go through
  NAT. The relay never dials the Mac's loopback, link-local or multicast
  addresses, or the VM's own NAT subnet. Set `ASAGIRI_HOST_EGRESS` for the
  engine to choose: `auto` (default), `always` (relay everything), `off`
  (relay nothing), or a comma-separated CIDR list, where `!` excludes a
  prefix (for example `10.0.0.0/8,!10.1.0.0/16`). Not verified on a real
  split-tunnel or full-tunnel VPN, or with a security network extension
  (Kiri-319, Kiri-367; [#149](https://github.com/AndreKurait/asagiri/issues/149),
  [#173](https://github.com/AndreKurait/asagiri/issues/173)).

- **Mac: Apple's shared NAT starts macOS Internet Sharing, which can break
  other software.** By default the VM's network card uses Apple's shared NAT
  (`VZNATNetworkDeviceAttachment`), which starts macOS `InternetSharing`.
  Two problems are reported upstream. Internet Sharing adds
  `scrub on <primary interface> all no-df` (pf anchor
  `com.apple.internet-sharing/shared_v4`), which clears the don't-fragment
  bit on the Mac's own traffic; on networks that drop fragments, large TLS
  1.3 ClientHellos then fail (Kiri-350). Its DNS proxy (`mDNSResponder` on
  `*:53`) makes Cloudflare WARP fail with `CF_DNS_PROXY_FAILURE` when WARP
  starts after the VM; the reported workaround is to connect WARP before
  Asagiri starts the VM (Kiri-383). To avoid both, turn shared NAT off:
  `asagiri vm set --shared-nat off`, Settings › Network › Outbound VM
  traffic › Host relay, `"shared_nat": false` in `~/.asagiri/vm.json`, or
  `ASAGIRI_SHARED_NAT=0` for the engine (it takes precedence over the
  file). It applies when the VM restarts. With shared NAT off the VM has no
  `eth0`: outbound TCP and DNS go through the host egress relay above,
  published ports reach containers over vsock, and ICMP and UDP other than
  DNS cannot reach other hosts (see the next entry). `asagiri vm status` and
  `asagiri diag` show the mode, and `asagiri vm set --shared-nat on`
  restores the default. Whether this removes the pf rule and WARP's
  conflict on a real Mac has not been checked
  ([#164](https://github.com/AndreKurait/asagiri/issues/164),
  [#184](https://github.com/AndreKurait/asagiri/issues/184)).

- **Mac: ICMP (`ping`) from containers to external hosts can receive no
  replies.** Asagiri's macOS VM uses Apple's `VZNATNetworkDeviceAttachment`
  (`vmnet` shared NAT). When shared NAT is turned off, the VM has no `eth0`
  NIC, so outbound TCP and DNS are relayed through the Mac host over vsock
  while ICMP has no external relay or NAT path. When a VPN tunnel or network
  extension is active, Asagiri relays routed TCP destinations and DNS over vsock
  while ICMP still goes out `eth0` instead of the tunnel. On some macOS 15+
  configurations, `InternetSharing` also drops guest ICMP echo packets even
  when TCP and DNS work. Use TCP or HTTP probes for reachability checks inside
  macOS containers for now (Kiri #1413).

- **Linux: a stale user fontconfig cache (`~/.cache/fontconfig`) can stall
  WebKit2GTK on first window launch.** On some Ubuntu-based desktops, stale
  `~/.cache/fontconfig/*.cache-*` files cause WebKit2GTK's `WebKitWebProcess`
  to spin in user space before first paint. If the local window page has not
  loaded after 5 seconds while `~/.cache/fontconfig` is populated, `asagiri ui`
  logs a warning to `~/.asagiri/logs/ui.log`, records a bypass stamp, and
  restarts the window with an isolated cache in `~/.asagiri/cache/ui` without
  deleting your files (`asagiri doctor` notes the active bypass). Run
  `fc-cache -rf` (or move `~/.cache/fontconfig` aside) to rebuild your user
  fontconfig cache for all desktop apps; Asagiri retires the bypass automatically
  once the cache changes.
